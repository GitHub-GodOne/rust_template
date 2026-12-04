import axios from "axios";
import { locale, t } from "../i18n";
import { useAuthStore } from "../stores/auth";
import { type Notice, recordFailure, requestId } from "../utils/diagnostics";
import { askForReauth } from "./reauth";

type ApiEnvelope<T> = {
  success: boolean;
  code: string;
  message: string;
  data: T | null;
};

type RefreshResponse = {
  token: string;
  refresh_token: string;
};

export const apiClient = axios.create({
  baseURL: "/api",
  timeout: 15_000,
});

let refreshRequest: Promise<RefreshResponse> | null = null;

export class ApiRequestError extends Error {
  constructor(
    message: string,
    public readonly status?: number,
    public readonly code?: string,
    public readonly diagnostic?: Notice,
  ) {
    super(message);
    this.name = "ApiRequestError";
  }
}

function refreshSession(refreshToken: string) {
  if (!refreshRequest) {
    refreshRequest = axios
      .post<ApiEnvelope<RefreshResponse>>(
        "/api/auth/refresh",
        { refresh_token: refreshToken },
        { timeout: 15_000, headers: { "x-request-id": requestId() } },
      )
      .then((response) => {
        const data = response.data.data;
        if (!data || useAuthStore.getState().refreshToken !== refreshToken) {
          throw new Error(t("登录状态已变化，请重新登录"));
        }
        useAuthStore
          .getState()
          .setTokens({ token: data.token, refreshToken: data.refresh_token });
        return data;
      })
      .finally(() => {
        refreshRequest = null;
      });
  }
  return refreshRequest;
}

apiClient.interceptors.request.use((config) => {
  const token = useAuthStore.getState().accessToken;
  if (token) {
    config.headers.Authorization = `Bearer ${token}`;
  }
  config.headers["x-request-id"] = requestId();
  // The backend translates error messages for English clients.
  config.headers["Accept-Language"] = locale;

  return config;
});

function serviceName(config?: {
  method?: string;
  url?: string;
  baseURL?: string;
}) {
  const path = (config?.url ?? "").split(/[?#]/, 1)[0];
  const endpoint =
    config?.baseURL === "/api" && !path.startsWith("/api/")
      ? `/api/${path.replace(/^\//, "")}`
      : path;
  return `${(config?.method ?? "GET").toUpperCase()} ${endpoint}`;
}

apiClient.interceptors.response.use(
  (response) => {
    if (response.data?.success === false) {
      const { message, code } = response.data;
      const notice = recordFailure(message || t("请求失败，请稍后重试"), {
        code: code || "BUSINESS_ERROR",
        service: serviceName(response.config),
        traceId:
          response.headers?.["x-request-id"] ??
          response.config.headers["x-request-id"],
        status: response.status,
      });
      throw new ApiRequestError(
        notice.message,
        response.status,
        notice.code,
        notice,
      );
    }
    return response;
  },
  async (error) => {
    const originalRequest = error.config;
    const refreshToken = useAuthStore.getState().refreshToken;
    const token = useAuthStore.getState().accessToken;
    const isCurrentSessionRequest =
      Boolean(token) &&
      originalRequest?.headers?.Authorization === `Bearer ${token}`;
    let requestError = error;

    // Sensitive operations: confirm the password once, then retry.
    if (
      error.response?.status === 403 &&
      error.response?.data?.code === "REAUTH_REQUIRED" &&
      originalRequest &&
      !originalRequest._reauthRetry
    ) {
      originalRequest._reauthRetry = true;
      if (await askForReauth()) {
        return apiClient(originalRequest);
      }
      return Promise.reject(
        new ApiRequestError(
          t("已取消：需要确认密码才能继续"),
          403,
          "REAUTH_CANCELLED",
        ),
      );
    }

    if (
      error.response?.status === 401 &&
      refreshToken &&
      isCurrentSessionRequest &&
      originalRequest &&
      !originalRequest._retry &&
      originalRequest?.url !== "/auth/refresh" &&
      originalRequest?.url !== "/auth/login"
    ) {
      originalRequest._retry = true;
      try {
        const data = await refreshSession(refreshToken);
        originalRequest.headers.Authorization = `Bearer ${data.token}`;
        return apiClient(originalRequest);
      } catch (refreshError) {
        requestError = refreshError;
        if (
          axios.isAxiosError(refreshError) &&
          refreshError.response?.status === 401 &&
          useAuthStore.getState().refreshToken === refreshToken
        ) {
          useAuthStore.getState().signOut();
        }
      }
    } else if (
      error.response?.status === 401 &&
      isCurrentSessionRequest &&
      originalRequest?.url !== "/auth/login"
    ) {
      useAuthStore.getState().signOut();
    }

    if (axios.isCancel(requestError)) return Promise.reject(requestError);
    if (!axios.isAxiosError(requestError)) return Promise.reject(requestError);
    const message =
      requestError.response?.data?.message ??
      (requestError.code === "ECONNABORTED"
        ? t("请求超时，请稍后重试")
        : !requestError.response
          ? t("无法连接服务器，请检查网络后重试")
          : t("请求失败，请稍后重试"));
    const status = requestError.response?.status;
    const code =
      requestError.response?.data?.code ||
      (status ? `HTTP_${status}` : requestError.code || "NETWORK_ERROR");
    const notice = recordFailure(message, {
      code,
      status,
      service: serviceName(requestError.config),
      traceId:
        requestError.response?.headers?.["x-request-id"] ??
        requestError.config?.headers?.["x-request-id"],
    });
    return Promise.reject(new ApiRequestError(message, status, code, notice));
  },
);

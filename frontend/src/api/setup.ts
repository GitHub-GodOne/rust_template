import axios from "axios";
import { t } from "../i18n";
import { recordFailure, requestId } from "../utils/diagnostics";

type ApiEnvelope<T> = {
  success: boolean;
  code: string;
  message: string;
  data: T | null;
};

export type SetupStatus = {
  configured: boolean;
  phase: "setup" | "restarting" | "ready";
  environment: string;
  config_file: string | null;
  port: number | null;
};

export type SetupDatabase = {
  engine: "postgres";
  host: string;
  port: number;
  username: string;
  password: string;
  database: string;
  ssl_mode: "disable" | "prefer" | "require" | "verify-ca" | "verify-full";
};

export type DatabaseTestResult = {
  connected: boolean;
  engine: "postgres";
  database_exists: boolean;
  initialized: boolean;
};

export type SetupAdmin = {
  name: string;
  email: string;
  password: string;
};

export type InstallResult = {
  configured: boolean;
  config_file: string;
  migrations_applied: boolean;
  default_data_created: boolean;
  admin_created: boolean;
};

const setupClient = axios.create({
  baseURL: "/api/setup",
  timeout: 12_000,
});

setupClient.interceptors.request.use((config) => {
  config.headers["x-request-id"] = requestId();
  return config;
});

function unwrap<T>(response: { data: ApiEnvelope<T> }): T {
  if (!response.data.success || response.data.data === null) {
    throw new Error(response.data.message || t("请求失败"));
  }
  return response.data.data;
}

function setupError(error: unknown): Error {
  if (axios.isAxiosError(error)) {
    const status = error.response?.status;
    const message =
      error.response?.data?.message ||
      (error.code === "ECONNABORTED"
        ? t("连接测试超时，请检查数据库地址和网络")
        : error.message === "Network Error"
          ? t("无法连接安装服务，请确认后端仍在运行")
          : error.message || t("请求失败"));
    const diagnostic = recordFailure(message, {
      code: error.response?.data?.code || error.code || "SETUP_ERROR",
      status,
      service: `${(error.config?.method ?? "GET").toUpperCase()} /api/setup${error.config?.url ?? ""}`,
      traceId:
        error.response?.headers?.["x-request-id"] ??
        error.config?.headers?.["x-request-id"],
    });
    return Object.assign(new Error(message), { diagnostic });
  }
  return error instanceof Error ? error : new Error(t("请求失败"));
}

export async function getSetupStatus(): Promise<SetupStatus> {
  try {
    return unwrap(
      await setupClient.get<ApiEnvelope<SetupStatus>>("/status", {
        timeout: 5_000,
      }),
    );
  } catch (error) {
    throw setupError(error);
  }
}

export async function testSetupDatabase(
  database: SetupDatabase,
): Promise<DatabaseTestResult> {
  try {
    return unwrap(
      await setupClient.post<ApiEnvelope<DatabaseTestResult>>("/test", {
        database,
      }),
    );
  } catch (error) {
    throw setupError(error);
  }
}

export async function completeSetup(input: {
  database: SetupDatabase;
  admin: SetupAdmin;
}): Promise<InstallResult> {
  try {
    return unwrap(
      await setupClient.post<ApiEnvelope<InstallResult>>("/complete", input, {
        timeout: 120_000,
      }),
    );
  } catch (error) {
    throw setupError(error);
  }
}

import { Button, Result, Spin } from "antd";
import type { ReactNode } from "react";
import { Suspense, lazy, useEffect, useState } from "react";
import { Navigate, Route, Routes, useLocation } from "react-router-dom";
import { current } from "../api/auth";
import { getSetupStatus } from "../api/setup";
import { applyAccountLocale, t } from "../i18n";
import { AdminLayout } from "../layouts/AdminLayout";
import { LoginPage } from "../pages/auth/LoginPage";
import { HomePage } from "../pages/home/HomePage";
import { useAuthStore } from "../stores/auth";
import { reportError } from "../utils/diagnostics";

const ProfilePage = lazy(() =>
  import("../pages/profile/ProfilePage").then((m) => ({
    default: m.ProfilePage,
  })),
);
const PublicMusicRadio = lazy(() =>
  import("../pages/public-audio/PublicMusicRadio").then((m) => ({
    default: m.PublicMusicRadio,
  })),
);
const PublicRemoteAudioPage = lazy(() =>
  import("../pages/public-audio/PublicRemoteAudioPage").then((m) => ({
    default: m.PublicRemoteAudioPage,
  })),
);
const SetupPage = lazy(() =>
  import("../pages/setup/SetupPage").then((m) => ({ default: m.SetupPage })),
);
const AiImagesPage = lazy(() =>
  import("../pages/system/ai-images/AiImagesPage").then((m) => ({
    default: m.AiImagesPage,
  })),
);
const ApiKeysPage = lazy(() =>
  import("../pages/system/api-keys/ApiKeysPage").then((m) => ({
    default: m.ApiKeysPage,
  })),
);
const BackupsPage = lazy(() =>
  import("../pages/system/backups/BackupsPage").then((m) => ({
    default: m.BackupsPage,
  })),
);
const CertificatesPage = lazy(() =>
  import("../pages/system/certificates/CertificatesPage").then((m) => ({
    default: m.CertificatesPage,
  })),
);
const ChatMessagesPage = lazy(() =>
  import("../pages/system/chat-messages/ChatMessagesPage").then((m) => ({
    default: m.ChatMessagesPage,
  })),
);
const BookmarksPage = lazy(
  () => import("../pages/system/bookmarks/BookmarksPage"),
);
const CommandsPage = lazy(() =>
  import("../pages/system/commands/CommandsPage").then((m) => ({
    default: m.CommandsPage,
  })),
);
const ArticleEditorPage = lazy(() =>
  import("../pages/system/content/ArticleEditorPage").then((m) => ({
    default: m.ArticleEditorPage,
  })),
);
const ContentPage = lazy(() =>
  import("../pages/system/content/ContentPage").then((m) => ({
    default: m.ContentPage,
  })),
);
const DatabasePage = lazy(() =>
  import("../pages/system/database/DatabasePage").then((m) => ({
    default: m.DatabasePage,
  })),
);
const DdnsPage = lazy(() =>
  import("../pages/system/ddns/DdnsPage").then((m) => ({
    default: m.DdnsPage,
  })),
);
const DepartmentsPage = lazy(() =>
  import("../pages/system/departments/DepartmentsPage").then((m) => ({
    default: m.DepartmentsPage,
  })),
);
const DockSettingsPage = lazy(() =>
  import("../pages/system/dock/DockSettingsPage").then((m) => ({
    default: m.DockSettingsPage,
  })),
);
const DocsPage = lazy(() =>
  import("../pages/system/docs/DocsPage").then((m) => ({
    default: m.DocsPage,
  })),
);
const EmailTemplatesPage = lazy(() =>
  import("../pages/system/email-templates/EmailTemplatesPage").then((m) => ({
    default: m.EmailTemplatesPage,
  })),
);
const FilesPage = lazy(() =>
  import("../pages/system/files/FilesPage").then((m) => ({
    default: m.FilesPage,
  })),
);
const HttpClientPage = lazy(() =>
  import("../pages/system/http-client/HttpClientPage").then((m) => ({
    default: m.HttpClientPage,
  })),
);
const ImPage = lazy(() =>
  import("../pages/system/im/ImPage").then((m) => ({ default: m.ImPage })),
);
const LogsPage = lazy(() =>
  import("../pages/system/logs/LogsPage").then((m) => ({
    default: m.LogsPage,
  })),
);
const MenusPage = lazy(() =>
  import("../pages/system/menus/MenusPage").then((m) => ({
    default: m.MenusPage,
  })),
);
const MonitoringPage = lazy(() =>
  import("../pages/system/monitoring/MonitoringPage").then((m) => ({
    default: m.MonitoringPage,
  })),
);
const NotificationsPage = lazy(() =>
  import("../pages/system/notifications/NotificationsPage").then((m) => ({
    default: m.NotificationsPage,
  })),
);
const PaymentsPage = lazy(() =>
  import("../pages/system/payments/PaymentsPage").then((m) => ({
    default: m.PaymentsPage,
  })),
);
const PermissionsPage = lazy(() =>
  import("../pages/system/permissions/PermissionsPage").then((m) => ({
    default: m.PermissionsPage,
  })),
);
const ProjectCliPage = lazy(() =>
  import("../pages/system/project-cli/ProjectCliPage").then((m) => ({
    default: m.ProjectCliPage,
  })),
);
const RatholePage = lazy(() =>
  import("../pages/system/rathole/RatholePage").then((m) => ({
    default: m.RatholePage,
  })),
);
const RecycleBinPage = lazy(() =>
  import("../pages/system/recycle-bin/RecycleBinPage").then((m) => ({
    default: m.RecycleBinPage,
  })),
);
const RemoteAudioPage = lazy(() =>
  import("../pages/system/remote-audio/RemoteAudioPage").then((m) => ({
    default: m.RemoteAudioPage,
  })),
);
const RolesPage = lazy(() =>
  import("../pages/system/roles/RolesPage").then((m) => ({
    default: m.RolesPage,
  })),
);
const ScheduledTasksPage = lazy(() =>
  import("../pages/system/scheduled-tasks/ScheduledTasksPage").then((m) => ({
    default: m.ScheduledTasksPage,
  })),
);
const SessionsPage = lazy(() =>
  import("../pages/system/sessions/SessionsPage").then((m) => ({
    default: m.SessionsPage,
  })),
);
const SettingsPage = lazy(() =>
  import("../pages/system/settings/SettingsPage").then((m) => ({
    default: m.SettingsPage,
  })),
);
const StartupCommandsPage = lazy(() =>
  import("../pages/system/startup-commands/StartupCommandsPage").then((m) => ({
    default: m.StartupCommandsPage,
  })),
);
const StaticHostingPage = lazy(() =>
  import("../pages/system/static-hosting/StaticHostingPage").then((m) => ({
    default: m.StaticHostingPage,
  })),
);
const StorageProfilesPage = lazy(() =>
  import("../pages/system/storage/StorageProfilesPage").then((m) => ({
    default: m.StorageProfilesPage,
  })),
);
const TenantsPage = lazy(() =>
  import("../pages/system/tenants/TenantsPage").then((m) => ({
    default: m.TenantsPage,
  })),
);
const UploadTasksPage = lazy(() =>
  import("../pages/system/upload-tasks/UploadTasksPage").then((m) => ({
    default: m.UploadTasksPage,
  })),
);
const UploadsPage = lazy(() =>
  import("../pages/system/uploads/UploadsPage").then((m) => ({
    default: m.UploadsPage,
  })),
);
const UsersPage = lazy(() =>
  import("../pages/system/users/UsersPage").then((m) => ({
    default: m.UsersPage,
  })),
);
const WorkOrdersPage = lazy(() =>
  import("../pages/system/work-orders/WorkOrdersPage").then((m) => ({
    default: m.WorkOrdersPage,
  })),
);

function SetupBoundary({ children }: { children: ReactNode }) {
  const setup = useLocation().pathname === "/setup";
  const [configured, setConfigured] = useState<boolean>();

  useEffect(() => {
    let mounted = true;
    getSetupStatus()
      .then((status) => {
        if (mounted) {
          setConfigured(status.configured);
        }
      })
      .catch(() => {
        if (mounted) {
          setConfigured(!setup);
        }
      });
    return () => {
      mounted = false;
    };
  }, [setup]);

  if (configured === undefined) {
    return (
      <div className="route-loading">
        <Spin />
      </div>
    );
  }
  if (!configured && !setup) {
    return <Navigate replace to="/setup" />;
  }
  if (configured && setup) {
    return <Navigate replace to="/login" />;
  }
  return (
    <Suspense
      fallback={
        <div className="route-loading">
          <Spin />
        </div>
      }
    >
      {children}
    </Suspense>
  );
}

function RequireAuth({ children }: { children: ReactNode }) {
  const token = useAuthStore((state) => state.accessToken);
  const setSession = useAuthStore((state) => state.setSession);
  const location = useLocation();
  const [hydrating, setHydrating] = useState(Boolean(token));
  const [sessionError, setSessionError] = useState<string | null>(null);
  const [retry, setRetry] = useState(0);

  // biome-ignore lint/correctness/useExhaustiveDependencies: retry explicitly reloads the session after a transient failure.
  useEffect(() => {
    if (!token) {
      setHydrating(false);
      return;
    }

    let mounted = true;
    setHydrating(true);
    setSessionError(null);
    current()
      .then((session) => {
        if (!mounted) {
          return;
        }
        setSession({
          user: {
            pid: session.pid,
            name: session.name,
            email: session.email,
          },
          roles: session.roles,
          permissions: session.permissions,
          menus: session.menus,
          desktopCatalog: session.desktop_catalog,
          tenant: session.tenant ?? null,
          departments: session.departments,
          currentDepartment: session.current_department ?? null,
          dataScopes: session.data_scopes,
          effectiveDataScope: session.effective_data_scope,
        });
        applyAccountLocale(session.pid, session.locale);
      })
      .catch((error: unknown) => {
        if (mounted) {
          reportError(error);
          setSessionError(
            error instanceof Error ? error.message : t("暂时无法连接服务器"),
          );
        }
      })
      .finally(() => {
        if (mounted) {
          setHydrating(false);
        }
      });

    return () => {
      mounted = false;
    };
  }, [token, setSession, retry]);

  if (!token) {
    return <Navigate replace to="/login" state={{ from: location }} />;
  }

  if (hydrating) {
    return (
      <div className="route-loading">
        <Spin />
      </div>
    );
  }

  if (sessionError) {
    return (
      <Result
        status="warning"
        title={t("暂时无法加载登录状态")}
        subTitle={sessionError}
        extra={
          <Button type="primary" onClick={() => setRetry((value) => value + 1)}>
            {t("重试")}
          </Button>
        }
      />
    );
  }

  return children;
}

const PERMISSION_FALLBACK_PATH = "/admin/dashboard";

function RequirePermission({
  permission,
  children,
}: {
  permission: string | string[];
  children: ReactNode;
}) {
  const hasPermission = useAuthStore((state) => state.hasPermission);
  const location = useLocation();

  if (
    !(Array.isArray(permission)
      ? permission.some(hasPermission)
      : hasPermission(permission))
  ) {
    // Redirecting from the fallback page itself would loop forever.
    if (location.pathname === PERMISSION_FALLBACK_PATH) {
      return (
        <Result
          status="403"
          title="403"
          subTitle={t("当前账号没有访问此页面的权限")}
        />
      );
    }
    return <Navigate replace to={PERMISSION_FALLBACK_PATH} />;
  }

  return children;
}

const PublicSpace = lazy(() => import("../pages/public/PublicSpace"));

export function AppRouter() {
  const { pathname } = useLocation();
  if (pathname.startsWith("/public/share/")) {
    return (
      <Suspense
        fallback={
          <div className="route-loading">
            <Spin />
          </div>
        }
      >
        <Routes>
          <Route
            path="/public/share/:slug"
            element={<PublicSpace key={pathname} />}
          />
        </Routes>
      </Suspense>
    );
  }
  return (
    <SetupBoundary>
      <Routes>
        <Route path="/setup" element={<SetupPage />} />
        <Route path="/login" element={<LoginPage />} />
        <Route path="/radio/:slug" element={<PublicRemoteAudioPage />} />
        <Route path="/radio/music/:slug" element={<PublicMusicRadio />} />
        <Route
          path="/admin"
          element={
            <RequireAuth>
              <AdminLayout />
            </RequireAuth>
          }
        >
          <Route index element={<Navigate replace to="/admin/dashboard" />} />
          <Route
            path="dashboard"
            element={
              <RequirePermission permission="dashboard:view">
                <HomePage />
              </RequirePermission>
            }
          />
          <Route
            path="system/users"
            element={
              <RequirePermission permission="system:user:list">
                <UsersPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/roles"
            element={
              <RequirePermission permission="system:role:list">
                <RolesPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/tenants"
            element={
              <RequirePermission permission="system:tenant:list">
                <TenantsPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/departments"
            element={
              <RequirePermission permission="system:department:list">
                <DepartmentsPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/menus"
            element={
              <RequirePermission permission="system:menu:list">
                <MenusPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/permissions"
            element={
              <RequirePermission permission="system:permission:list">
                <PermissionsPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/logs"
            element={
              <RequirePermission permission="system:log:list">
                <LogsPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/uploads"
            element={
              <RequirePermission permission="system:upload:list">
                <UploadsPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/upload-tasks"
            element={
              <RequirePermission permission="system:upload:list">
                <UploadTasksPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/files"
            element={
              <RequirePermission permission="system:file:list">
                <FilesPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/static-hosting"
            element={
              <RequirePermission permission="system:static_host:list">
                <StaticHostingPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/chat-messages"
            element={
              <RequirePermission permission="system:chat:list">
                <ChatMessagesPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/im"
            element={
              <RequirePermission permission="system:im:chat">
                <ImPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/storage"
            element={
              <RequirePermission permission="system:storage:list">
                <StorageProfilesPage />
              </RequirePermission>
            }
          />
          <Route path="system/settings" element={<SettingsPage />} />
          <Route path="system/bookmarks" element={<BookmarksPage />} />
          <Route path="system/dock" element={<DockSettingsPage />} />
          <Route path="profile" element={<ProfilePage />} />
          <Route
            path="system/sessions"
            element={
              <RequirePermission permission="system:session:list">
                <SessionsPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/recycle-bin"
            element={
              <RequirePermission permission="system:recycle:list">
                <RecycleBinPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/project-cli"
            element={
              <RequirePermission permission="system:project_cli:view">
                <ProjectCliPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/certificates"
            element={
              <RequirePermission permission="system:certificate:list">
                <CertificatesPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/ddns"
            element={
              <RequirePermission permission="system:ddns:view">
                <DdnsPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/http-client"
            element={
              <RequirePermission permission="system:http_client:config">
                <HttpClientPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/notifications"
            element={
              <RequirePermission permission="system:notification:list">
                <NotificationsPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/scheduled-tasks"
            element={
              <RequirePermission permission="system:scheduled_task:list">
                <ScheduledTasksPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/startup-commands"
            element={
              <RequirePermission permission="system:scheduled_task:list">
                <StartupCommandsPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/backups"
            element={
              <RequirePermission permission="system:backup:list">
                <BackupsPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/docs"
            element={
              <RequirePermission permission="system:docs:view">
                <DocsPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/monitoring"
            element={
              <RequirePermission permission="system:monitor:view">
                <MonitoringPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/commands"
            element={
              <RequirePermission permission="system:command:list">
                <CommandsPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/api-keys"
            element={
              <RequirePermission permission="system:api_key:list">
                <ApiKeysPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/ssh"
            element={
              <RequirePermission permission="system:ssh:list">
                {null}
              </RequirePermission>
            }
          />
          <Route
            path="system/vnc"
            element={
              <RequirePermission permission="system:vnc:list">
                {null}
              </RequirePermission>
            }
          />
          <Route
            path="system/claurst"
            element={
              <RequirePermission permission="system:claurst:list">
                {null}
              </RequirePermission>
            }
          />
          <Route
            path="system/remote-browser"
            element={
              <RequirePermission permission="system:remote_browser:list">
                {null}
              </RequirePermission>
            }
          />
          <Route
            path="system/rdp"
            element={
              <RequirePermission permission="system:rdp:list">
                {null}
              </RequirePermission>
            }
          />
          <Route
            path="system/database"
            element={
              <RequirePermission permission="system:database:list">
                <DatabasePage />
              </RequirePermission>
            }
          />
          <Route
            path="system/remote-audio"
            element={
              <RequirePermission permission="system:remote_audio:list">
                <RemoteAudioPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/rathole"
            element={
              <RequirePermission permission="system:rathole:list">
                <RatholePage />
              </RequirePermission>
            }
          />
          <Route
            path="system/ai-images"
            element={
              <RequirePermission permission="system:ai_image:list">
                <AiImagesPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/email-templates"
            element={
              <RequirePermission permission="system:email_template:list">
                <EmailTemplatesPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/work-orders"
            element={
              <RequirePermission permission="system:work_order:list">
                <WorkOrdersPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/payments"
            element={
              <RequirePermission permission="system:payment_order:list">
                <PaymentsPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/content/articles/new"
            element={
              <RequirePermission permission="system:content_article:create">
                <ArticleEditorPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/content/articles/:id/edit"
            element={
              <RequirePermission permission="system:content_article:update">
                <ArticleEditorPage />
              </RequirePermission>
            }
          />
          <Route
            path="system/content"
            element={
              <RequirePermission permission="system:content_article:list">
                <ContentPage />
              </RequirePermission>
            }
          />
        </Route>
        <Route path="*" element={<Navigate replace to="/admin/dashboard" />} />
      </Routes>
    </SetupBoundary>
  );
}

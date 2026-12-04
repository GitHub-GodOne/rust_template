import { Button, Result, Spin } from "antd";
import type { ReactNode } from "react";
import { useEffect, useState } from "react";
import { Navigate, Route, Routes, useLocation } from "react-router-dom";
import { current } from "../api/auth";
import { getSetupStatus } from "../api/setup";
import { t } from "../i18n";
import { AdminLayout } from "../layouts/AdminLayout";
import { LoginPage } from "../pages/auth/LoginPage";
import { HomePage } from "../pages/home/HomePage";
import { ProfilePage } from "../pages/profile/ProfilePage";
import { PublicRemoteAudioPage } from "../pages/public-audio/PublicRemoteAudioPage";
import { PublicMusicRadio } from "../pages/public-audio/PublicMusicRadio";
import { SetupPage } from "../pages/setup/SetupPage";
import { AiImagesPage } from "../pages/system/ai-images/AiImagesPage";
import { ApiKeysPage } from "../pages/system/api-keys/ApiKeysPage";
import { BackupsPage } from "../pages/system/backups/BackupsPage";
import { CertificatesPage } from "../pages/system/certificates/CertificatesPage";
import { ChatMessagesPage } from "../pages/system/chat-messages/ChatMessagesPage";
import { CommandsPage } from "../pages/system/commands/CommandsPage";
import { ArticleEditorPage } from "../pages/system/content/ArticleEditorPage";
import { ContentPage } from "../pages/system/content/ContentPage";
import { DatabasePage } from "../pages/system/database/DatabasePage";
import { DdnsPage } from "../pages/system/ddns/DdnsPage";
import { DepartmentsPage } from "../pages/system/departments/DepartmentsPage";
import { DockSettingsPage } from "../pages/system/dock/DockSettingsPage";
import { DocsPage } from "../pages/system/docs/DocsPage";
import { EmailTemplatesPage } from "../pages/system/email-templates/EmailTemplatesPage";
import { FilesPage } from "../pages/system/files/FilesPage";
import { HttpClientPage } from "../pages/system/http-client/HttpClientPage";
import { ImPage } from "../pages/system/im/ImPage";
import { LogsPage } from "../pages/system/logs/LogsPage";
import { MenusPage } from "../pages/system/menus/MenusPage";
import { MonitoringPage } from "../pages/system/monitoring/MonitoringPage";
import { NotificationsPage } from "../pages/system/notifications/NotificationsPage";
import { PaymentsPage } from "../pages/system/payments/PaymentsPage";
import { PermissionsPage } from "../pages/system/permissions/PermissionsPage";
import { ProjectCliPage } from "../pages/system/project-cli/ProjectCliPage";
import { RatholePage } from "../pages/system/rathole/RatholePage";
import { RecycleBinPage } from "../pages/system/recycle-bin/RecycleBinPage";
import { RemoteAudioPage } from "../pages/system/remote-audio/RemoteAudioPage";
import { RolesPage } from "../pages/system/roles/RolesPage";
import { ScheduledTasksPage } from "../pages/system/scheduled-tasks/ScheduledTasksPage";
import { SessionsPage } from "../pages/system/sessions/SessionsPage";
import { SettingsPage } from "../pages/system/settings/SettingsPage";
import { StartupCommandsPage } from "../pages/system/startup-commands/StartupCommandsPage";
import { StaticHostingPage } from "../pages/system/static-hosting/StaticHostingPage";
import { StorageProfilesPage } from "../pages/system/storage/StorageProfilesPage";
import { TenantsPage } from "../pages/system/tenants/TenantsPage";
import { UploadTasksPage } from "../pages/system/upload-tasks/UploadTasksPage";
import { UploadsPage } from "../pages/system/uploads/UploadsPage";
import { UsersPage } from "../pages/system/users/UsersPage";
import { WorkOrdersPage } from "../pages/system/work-orders/WorkOrdersPage";
import { reportError } from "../utils/diagnostics";
import { useAuthStore } from "../stores/auth";

function SetupBoundary({ children }: { children: ReactNode }) {
  const location = useLocation();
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
          setConfigured(location.pathname !== "/setup");
        }
      });
    return () => {
      mounted = false;
    };
  }, [location.pathname]);

  if (configured === undefined) {
    return (
      <div className="route-loading">
        <Spin />
      </div>
    );
  }
  if (!configured && location.pathname !== "/setup") {
    return <Navigate replace to="/setup" />;
  }
  if (configured && location.pathname === "/setup") {
    return <Navigate replace to="/login" />;
  }
  return children;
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
  permission: string;
  children: ReactNode;
}) {
  const hasPermission = useAuthStore((state) => state.hasPermission);
  const location = useLocation();

  if (!hasPermission(permission)) {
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

export function AppRouter() {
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
          <Route
            path="system/settings"
            element={
              <RequirePermission permission="system:setting:list">
                <SettingsPage />
              </RequirePermission>
            }
          />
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

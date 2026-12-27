import {
  DeleteOutlined,
  EditOutlined,
  InfoCircleOutlined,
  PlayCircleOutlined,
  PlusOutlined,
  StopOutlined,
} from "@ant-design/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Alert,
  Button,
  DatePicker,
  Divider,
  Input,
  Modal,
  Popconfirm,
  Radio,
  Select,
  Space,
  Switch,
  Tag,
  Typography,
  message,
} from "antd";
import dayjs, { type Dayjs } from "dayjs";
import { useState } from "react";
import {
  type RatholeProfile,
  type SaveRatholeProfile,
  cancelRatholeActivation,
  createRatholeProfile,
  deleteRatholeProfile,
  fetchRatholeProfile,
  fetchRatholeProfiles,
  generateRatholeKeypair,
  startRatholeProfile,
  stopRatholeProfile,
  updateRatholeProfile,
} from "../../../api/admin/rathole";
import { Form } from "../../../components/Form";
import { CrudPage } from "../../../components/admin/CrudPage";
import { DataTable } from "../../../components/admin/DataTable";
import { PermissionButton } from "../../../components/admin/PermissionButton";
import { RuntimeHistory } from "../../../components/admin/RuntimeHistory";
import { t } from "../../../i18n";
import { useAuthStore } from "../../../stores/auth";
import { reportFormValidation } from "../../../utils/diagnostics";
import { TunnelInputs } from "./TunnelFields";
import {
  type TunnelFields,
  type TunnelMode,
  initialTunnel,
  parseTunnel,
  tunnelToml,
} from "./tunnelForm";
import "./rathole.css";

const serverTemplate = `[server]\nbind_addr = "0.0.0.0:2333"\ndefault_token = "change-me"\nheartbeat_interval = 30\n\n[server.transport]\ntype = "tcp"\n\n[server.services.web]\ntype = "tcp"\nbind_addr = "0.0.0.0:8080"\n`;
const clientTemplate = `[client]\nremote_addr = "example.com:2333"\ndefault_token = "change-me"\nheartbeat_timeout = 40\nretry_interval = 1\n\n[client.transport]\ntype = "tcp"\n\n[client.services.web]\ntype = "tcp"\nlocal_addr = "127.0.0.1:8080"\n`;
type FormValues = Omit<SaveRatholeProfile, "activate_at"> &
  TunnelFields & {
    proxy_url?: string;
    portSource: "pool" | "manual";
    timing: "now" | "later";
    when?: Dayjs;
  };

function readClientProxy(config: string) {
  let inTcpTransport = false;
  for (const line of config.split(/\r?\n/)) {
    if (/^\s*\[/.test(line)) {
      inTcpTransport = line.trim() === "[client.transport.tcp]";
    }
    if (inTcpTransport) {
      const match = line.match(/^\s*proxy\s*=\s*["'](.*)["']\s*$/);
      if (match) {
        return match[1];
      }
    }
  }
  return "";
}

function applyClientProxy(config: string, mode: string, proxyUrl?: string) {
  if (mode !== "client" && mode !== "auto") {
    return config;
  }
  const lines = config.split(/\r?\n/);
  const proxyLine = `proxy = ${JSON.stringify(proxyUrl?.trim() ?? "")}`;
  let tableStart = -1;
  let tableEnd = lines.length;
  for (let index = 0; index < lines.length; index += 1) {
    if (lines[index].trim() === "[client.transport.tcp]") {
      tableStart = index;
      continue;
    }
    if (tableStart >= 0 && index > tableStart && /^\s*\[/.test(lines[index])) {
      tableEnd = index;
      break;
    }
  }
  if (tableStart < 0) {
    if (!proxyUrl?.trim()) {
      return config;
    }
    return `${config.trimEnd()}\n\n[client.transport.tcp]\n${proxyLine}\n`;
  }
  const proxyIndex = lines.findIndex(
    (line, index) =>
      index > tableStart && index < tableEnd && /^\s*proxy\s*=/.test(line),
  );
  if (!proxyUrl?.trim()) {
    if (proxyIndex >= 0) {
      lines.splice(proxyIndex, 1);
    }
  } else if (proxyIndex >= 0) {
    lines[proxyIndex] = proxyLine;
  } else {
    lines.splice(tableStart + 1, 0, proxyLine);
  }
  return lines.join("\n");
}

export function RatholePage() {
  const [editing, setEditing] = useState<RatholeProfile | null>(null);
  const [simple, setSimple] = useState(true);
  const [open, setOpen] = useState(false);
  const [helpOpen, setHelpOpen] = useState(false);
  const [form] = Form.useForm<FormValues>();
  const qc = useQueryClient();
  const canManage = useAuthStore((s) =>
    s.hasPermission("system:rathole:manage"),
  );
  const canRun = useAuthStore((s) => s.hasPermission("system:rathole:run"));
  const timing = Form.useWatch("timing", form);
  const mode = Form.useWatch("mode", form);
  const query = useQuery({
    queryKey: ["rathole-profiles"],
    queryFn: fetchRatholeProfiles,
    refetchInterval: (q) => {
      const due = q.state.data?.reduce(
        (next, item) =>
          item.activate_at
            ? Math.min(next, Date.parse(item.activate_at))
            : next,
        Number.POSITIVE_INFINITY,
      );
      return due && Number.isFinite(due)
        ? Math.max(3000, Math.min(60000, due - Date.now() + 1200))
        : false;
    },
  });
  const reload = () => qc.invalidateQueries({ queryKey: ["rathole-profiles"] });
  const save = useMutation({
    mutationFn: (v: FormValues) => {
      const payload: SaveRatholeProfile = {
        name: v.name,
        mode: v.mode,
        enabled: v.enabled,
        activate_at: v.timing === "later" ? v.when?.toISOString() : null,
        verify_port:
          simple && v.mode === "client" && v.portSource === "pool"
            ? v.firstPort
            : undefined,
        config_toml: simple
          ? tunnelToml(v.mode as TunnelMode, v)
          : applyClientProxy(v.config_toml, v.mode, v.proxy_url),
      };
      return editing
        ? updateRatholeProfile(editing.id, payload)
        : createRatholeProfile(payload);
    },
    onError: reload,
    onSuccess: (profile) => {
      message.success(
        profile.activate_at ? t("已保存定时配置") : t("rathole 配置已保存"),
      );
      setOpen(false);
      reload();
    },
  });
  const remove = useMutation({
    mutationFn: deleteRatholeProfile,
    onSuccess: reload,
  });
  const cancel = useMutation({
    mutationFn: cancelRatholeActivation,
    onSuccess: reload,
  });
  const run = useMutation({
    mutationFn: ({ id, on }: { id: number; on: boolean }) =>
      on ? startRatholeProfile(id) : stopRatholeProfile(id),
    onSuccess: reload,
  });
  const openEdit = (item?: RatholeProfile) => {
    setEditing(item ?? null);
    const values = item?.pending_config ?? item;
    const fields = values
      ? parseTunnel(values.mode, values.config_toml)
      : initialTunnel;
    setSimple(Boolean(fields));
    form.resetFields();
    form.setFieldsValue({
      ...(fields ?? initialTunnel),
      portSource: values ? "manual" : "pool",
      firstPort: values ? fields?.firstPort : undefined,
      name: values?.name ?? "",
      mode: values?.mode ?? "client",
      config_toml: values?.config_toml ?? clientTemplate,
      proxy_url: values ? readClientProxy(values.config_toml) : "",
      enabled: values?.enabled ?? true,
      timing: item?.activate_at ? "later" : "now",
      when: item?.activate_at ? dayjs(item.activate_at) : undefined,
    });
    setOpen(true);
  };
  const detail = useMutation({
    mutationFn: fetchRatholeProfile,
    onSuccess: openEdit,
    gcTime: 0,
  });
  const changeEditor = (useForm: boolean) => {
    const current = form.getFieldsValue(true);
    const fields = parseTunnel(
      current.mode,
      applyClientProxy(current.config_toml, current.mode, current.proxy_url),
    );
    if (useForm) {
      const fill = () => {
        form.setFieldsValue({
          ...(fields ?? initialTunnel),
          portSource: fields || current.mode === "server" ? "manual" : "pool",
          firstPort:
            fields?.firstPort ??
            (current.mode === "server" ? initialTunnel.firstPort : undefined),
          mode: current.mode === "server" ? "server" : "client",
        });
        setSimple(true);
      };
      if (fields) fill();
      else
        Modal.confirm({
          title: t("切换到表单？"),
          content: t("自定义 TOML 无法完整转换，保存表单会替换原配置。"),
          onOk: fill,
        });
    } else {
      if (!editing && (!current.token || !current.controlHost)) {
        form.setFieldsValue({
          config_toml:
            current.mode === "server" ? serverTemplate : clientTemplate,
          proxy_url: "",
        });
        setSimple(false);
        return;
      }
      void form
        .validateFields([
          "controlHost",
          "controlPort",
          "token",
          "mappingHost",
          "protocol",
          "firstPort",
          "lastPort",
          "serviceName",
          "localPort",
          "mode",
        ])
        .then((v) => {
          form.setFieldsValue({
            config_toml: tunnelToml(v.mode as TunnelMode, v),
            proxy_url: "",
          });
          setSimple(false);
        })
        .catch(reportFormValidation);
    }
  };
  return (
    <div className="rathole-page">
      <CrudPage
        title={t("内网穿透（Rathole）")}
        extra={
          <Space wrap className="rathole-page-actions">
            <RuntimeHistory source="rathole" />
            <Button
              icon={<InfoCircleOutlined />}
              onClick={() => setHelpOpen(true)}
            >
              {t("配置帮助")}
            </Button>
            <PermissionButton
              permission="system:rathole:manage"
              type="primary"
              icon={<PlusOutlined />}
              disabled={detail.isPending}
              onClick={() => openEdit()}
            >
              {t("新建配置")}
            </PermissionButton>
          </Space>
        }
      >
        <Alert
          className="rathole-intro"
          type="info"
          showIcon
          message={t(
            "首次在服务端授权端口范围，之后只需在客户端添加映射。复杂配置可使用原生 TOML。",
          )}
        />
        <DataTable
          className="rathole-table"
          scroll={{ x: 720 }}
          rowKey="id"
          loading={query.isLoading}
          dataSource={query.data ?? []}
          columns={[
            { title: t("名称"), dataIndex: "name", width: 180 },
            { title: t("模式"), dataIndex: "mode", width: 100 },
            {
              title: t("状态"),
              width: 100,
              render: (_, r: RatholeProfile) => (
                <Tag color={r.running ? "green" : "default"}>
                  {r.last_error && !r.running
                    ? r.last_error
                    : r.running
                      ? t("运行中")
                      : t("已停止")}
                </Tag>
              ),
            },
            {
              title: t("启用"),
              width: 80,
              render: (_, r: RatholeProfile) => (
                <Tag color={r.enabled ? "blue" : "default"}>
                  {r.enabled ? t("是") : t("否")}
                </Tag>
              ),
            },
            {
              title: t("生效时间"),
              render: (_, r: RatholeProfile) =>
                r.activate_at ? (
                  <time dateTime={r.activate_at}>
                    {dayjs(r.activate_at).format("YYYY-MM-DD HH:mm:ss")}
                  </time>
                ) : (
                  "—"
                ),
            },
            {
              title: t("操作"),
              width: 220,
              fixed: "right",
              render: (_, r: RatholeProfile) => (
                <Space wrap className="rathole-row-actions">
                  <Button
                    size="small"
                    disabled={!canRun || r.has_active_config === false}
                    icon={r.running ? <StopOutlined /> : <PlayCircleOutlined />}
                    onClick={() => run.mutate({ id: r.id, on: !r.running })}
                  >
                    {r.running ? t("停止") : t("启动")}
                  </Button>
                  <Button
                    size="small"
                    aria-label={t("编辑")}
                    aria-haspopup="dialog"
                    disabled={!canManage}
                    icon={<EditOutlined />}
                    loading={detail.isPending && detail.variables === r.id}
                    onClick={() => detail.mutate(r.id)}
                  />
                  {r.activate_at && canManage && (
                    <Popconfirm
                      title={
                        r.has_active_config
                          ? t("取消此定时变更？")
                          : t("取消后将移除此待生效配置，是否继续？")
                      }
                      onConfirm={() => cancel.mutateAsync(r.id)}
                    >
                      <Button size="small">{t("取消定时")}</Button>
                    </Popconfirm>
                  )}
                  <Popconfirm
                    disabled={!canManage}
                    title={t("确认删除？")}
                    onConfirm={() => remove.mutate(r.id)}
                  >
                    <Button
                      size="small"
                      danger
                      aria-label={t("删除")}
                      disabled={!canManage}
                      icon={<DeleteOutlined />}
                    />
                  </Popconfirm>
                </Space>
              ),
            },
          ]}
        />
        <Modal
          className="rathole-editor-modal"
          open={open}
          title={editing ? t("编辑 Rathole 配置") : t("新建 Rathole 配置")}
          width="min(900px, 96vw)"
          okText={t("保存")}
          confirmLoading={save.isPending}
          onCancel={() => setOpen(false)}
          onOk={() =>
            form
              .validateFields()
              .then((v) => save.mutate(v))
              .catch(reportFormValidation)
          }
        >
          <Form
            form={form}
            layout="vertical"
            onValuesChange={(changed, current) => {
              if (!simple || current.mode !== "client") return;
              if (
                "portSource" in changed ||
                (current.portSource === "pool" &&
                  ["controlHost", "controlPort", "token", "protocol"].some(
                    (key) => key in changed,
                  ))
              ) {
                form.setFieldsValue({ firstPort: undefined, serviceName: "" });
              }
            }}
          >
            <Radio.Group
              value={simple}
              onChange={(e) => changeEditor(e.target.value)}
              optionType="button"
              buttonStyle="solid"
              style={{ marginBottom: 16 }}
              options={[
                { value: true, label: t("表单配置") },
                { value: false, label: "TOML" },
              ]}
            />
            <div className="tunnel-grid">
              <Form.Item
                name="name"
                label={t("名称")}
                rules={[{ required: true }]}
              >
                <Input />
              </Form.Item>
              <Form.Item name="timing" label={t("保存后生效方式")}>
                <Radio.Group
                  optionType="button"
                  buttonStyle="solid"
                  options={[
                    { value: "now", label: t("立即生效") },
                    { value: "later", label: t("定时生效") },
                  ]}
                />
              </Form.Item>
              {timing === "later" && (
                <Form.Item
                  name="when"
                  label={t("生效时间")}
                  rules={[
                    { required: true, message: t("请选择生效时间") },
                    {
                      validator: (_, value?: Dayjs) =>
                        !value || value.isAfter(dayjs())
                          ? Promise.resolve()
                          : Promise.reject(
                              new Error(t("生效时间必须晚于当前时间")),
                            ),
                    },
                  ]}
                >
                  <DatePicker
                    showTime
                    format="YYYY-MM-DD HH:mm:ss"
                    style={{ width: "100%" }}
                  />
                </Form.Item>
              )}
            </div>
            {simple ? (
              <>
                <Form.Item name="mode" label={t("运行模式")}>
                  <Radio.Group
                    onChange={(e) => {
                      form.setFieldsValue({
                        controlHost:
                          e.target.value === "server" ? "0.0.0.0" : "",
                        mappingHost: "127.0.0.1",
                        localPort: 8080,
                        portSource:
                          e.target.value === "client" ? "pool" : "manual",
                        firstPort:
                          e.target.value === "server"
                            ? initialTunnel.firstPort
                            : undefined,
                        lastPort: undefined,
                        serviceName: "",
                      });
                    }}
                    options={[
                      { value: "client", label: t("客户端映射") },
                      { value: "server", label: t("服务端端口池") },
                    ]}
                  />
                </Form.Item>
                <TunnelInputs server={mode === "server"} />
              </>
            ) : (
              <>
                <Form.Item name="mode" label={t("运行模式")}>
                  <Select
                    options={[
                      { value: "auto", label: t("自动") },
                      { value: "server", label: t("服务端") },
                      { value: "client", label: t("客户端") },
                    ]}
                  />
                </Form.Item>
                <Alert
                  type="info"
                  showIcon
                  message={t(
                    "客户端代理只影响客户端连接服务端的出站连接；控制流和映射数据会复用同一条已建立的代理隧道，返回方向也会沿该隧道传输。",
                  )}
                  style={{ marginBottom: 12 }}
                />
                <Form.Item
                  name="proxy_url"
                  label={t("客户端出站代理（可选）")}
                  extra={t(
                    "填写 socks5:// 或 http:// 地址，例如 socks5://user:password@127.0.0.1:1080；留空表示直连。",
                  )}
                >
                  <Input
                    disabled={mode === "server"}
                    placeholder="socks5://127.0.0.1:1080"
                  />
                </Form.Item>
                <Space wrap className="rathole-template-actions">
                  <Button
                    onClick={() =>
                      form.setFieldsValue({
                        mode: "server",
                        config_toml: serverTemplate,
                        proxy_url: "",
                      })
                    }
                  >
                    {t("服务端模板")}
                  </Button>
                  <Button
                    onClick={() =>
                      form.setFieldsValue({
                        mode: "client",
                        config_toml: clientTemplate,
                        proxy_url: "",
                      })
                    }
                  >
                    {t("客户端模板")}
                  </Button>
                  <Button
                    onClick={async () => {
                      const k = await generateRatholeKeypair();
                      Modal.info({
                        className: "rathole-key-modal",
                        title: t("Noise 密钥对"),
                        content: (
                          <pre>{`Private Key:\n${k.private_key}\n\nPublic Key:\n${k.public_key}`}</pre>
                        ),
                      });
                    }}
                  >
                    {t("生成 Noise 密钥")}
                  </Button>
                </Space>
                <Form.Item
                  className="rathole-config-field"
                  name="config_toml"
                  label="TOML"
                  rules={[{ required: true }]}
                >
                  <Input.TextArea autoSize={{ minRows: 18, maxRows: 30 }} />
                </Form.Item>
              </>
            )}
            <Form.Item
              name="enabled"
              valuePropName="checked"
              label={t("生效时启动并随后台自动运行")}
            >
              <Switch />
            </Form.Item>
          </Form>
        </Modal>
        <Modal
          className="rathole-help-modal"
          open={helpOpen}
          title={t("Rathole 配置帮助")}
          width="min(980px, 96vw)"
          footer={
            <Button type="primary" onClick={() => setHelpOpen(false)}>
              {t("知道了")}
            </Button>
          }
          onCancel={() => setHelpOpen(false)}
        >
          <Typography>
            <Typography.Title level={4}>
              {t("一、它解决什么问题")}
            </Typography.Title>
            <Typography.Paragraph>
              {t(
                "Rathole 是反向代理内网穿透工具。公网服务器运行服务端，内网机器运行客户端；客户端主动连接服务端，外部访问服务端端口后，流量会转发到内网客户端的本地服务。适合内网网站、远程桌面、SSH、NAS、摄像头和临时开发环境。",
              )}
            </Typography.Paragraph>
            <Typography.Title level={4}>
              {t("二、最常见的配置方式")}
            </Typography.Title>
            <Typography.Paragraph>
              {t(
                "表单模式下先在服务端指定控制端口、令牌和映射范围，客户端填写相同协议和令牌，选择其中一个映射端口即可。原生 TOML 模式下先在公网机器创建“服务端”配置，再在内网机器创建“客户端”配置。两边的 remote_addr、服务名称和 token 必须对应；服务端 bind_addr 是公网监听地址，客户端 local_addr 是内网实际服务地址。",
              )}
            </Typography.Paragraph>
            <Divider orientation="left">{t("服务端示例")}</Divider>
            <Typography.Text
              code
            >{`[server]\nbind_addr = "0.0.0.0:2333"\ndefault_token = "change-me"\n\n[server.transport]\ntype = "tcp"\n\n[server.services.web]\ntype = "tcp"\nbind_addr = "0.0.0.0:8080"`}</Typography.Text>
            <Divider orientation="left">{t("客户端示例")}</Divider>
            <Typography.Text
              code
            >{`[client]\nremote_addr = "public-server.example.com:2333"\ndefault_token = "change-me"\n\n[client.transport]\ntype = "tcp"\n\n[client.services.web]\ntype = "tcp"\nlocal_addr = "127.0.0.1:8080"`}</Typography.Text>
            <Typography.Title level={4}>
              {t("三、配置选项说明")}
            </Typography.Title>
            <Typography.Paragraph>
              <Typography.Text strong>server / client：</Typography.Text>
              {t(
                "顶层运行模式。server 负责公网监听和端口映射，client 负责连接服务端并转发本地服务。一个配置文件通常只放一个顶层区块；选择“自动”时必须只能存在其中一个。",
              )}
            </Typography.Paragraph>
            <Typography.Paragraph>
              <Typography.Text strong>transport.type：</Typography.Text>
              {t(
                "tcp 最简单；tls 用于证书加密；noise 使用 Noise 密钥协商；websocket 适合需要通过 WebSocket 网络环境的场景。",
              )}
            </Typography.Paragraph>
            <Typography.Paragraph>
              <Typography.Text strong>services：</Typography.Text>
              {t(
                "每个服务是一个映射，名称必须在服务端和客户端一致。type 可填 tcp 或 udp；服务端用 bind_addr 暴露端口，客户端用 local_addr 指向内网服务。",
              )}
            </Typography.Paragraph>
            <Typography.Paragraph>
              <Typography.Text strong>token / default_token：</Typography.Text>
              {t(
                "用于服务端和客户端认证。建议修改默认值，并为不同服务使用独立 token。",
              )}
            </Typography.Paragraph>
            <Typography.Paragraph>
              <Typography.Text strong>heartbeat / retry：</Typography.Text>
              {t(
                "heartbeat_interval、heartbeat_timeout 用于检测连接；retry_interval 控制客户端断线重连间隔。网络不稳定时可以适当增大超时。",
              )}
            </Typography.Paragraph>
            <Typography.Paragraph>
              <Typography.Text strong>tcp.proxy：</Typography.Text>
              {t(
                "可填 socks5:// 或 http:// 代理地址，适合客户端只能通过代理访问公网的网络。",
              )}
            </Typography.Paragraph>
            <Typography.Text
              code
            >{`[client.transport.tcp]\nproxy = "socks5://user:password@127.0.0.1:1080"`}</Typography.Text>
            <Typography.Paragraph>
              {t(
                "跨境或 IP 被封禁的场景：如果中国内网客户端无法直接连接美国服务端，在“客户端出站代理”中填写可用的 SOCKS5/HTTP 代理，例如 socks5://127.0.0.1:1080。保存后页面会自动写入 [client.transport.tcp] 的 proxy 配置。代理只需要配置在客户端；Rathole 建立连接后，控制流、TCP/UDP 映射数据以及返回方向都会复用这条代理隧道。",
              )}
            </Typography.Paragraph>
            <Typography.Title level={4}>
              {t("四、常见使用场景")}
            </Typography.Title>
            <Typography.Paragraph>
              {t(
                "内网网站：服务端暴露 8080，客户端 local_addr 指向 127.0.0.1:8080。SSH/RDP：服务类型仍使用 tcp，将 local_addr 指向 22 或 3389。UDP 服务：两边对应服务的 type 都改成 udp。多台内网机器：每台客户端单独建一个配置档案，或在同一客户端配置中增加多个 services。",
              )}
            </Typography.Paragraph>
            <Typography.Title level={4}>{t("五、安全和排错")}</Typography.Title>
            <Typography.Paragraph>
              {t(
                "不要把 change-me 留在生产环境；TLS 服务器需要 pkcs12 和 pkcs12_password；Noise 模式需要把客户端 local_private_key 与服务端 remote_public_key 正确配对。启动失败时先点击保存校验，检查地址、端口、token、服务名称和防火墙；公网服务器还需要放行 bind_addr 对应端口。配置修改后 Rathole 会通过配置文件热加载，运行中的连接可能会短暂重连。",
              )}
            </Typography.Paragraph>
          </Typography>
        </Modal>
      </CrudPage>
    </div>
  );
}

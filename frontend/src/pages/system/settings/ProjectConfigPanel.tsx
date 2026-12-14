import { ReloadOutlined } from "@ant-design/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Alert,
  Button,
  Card,
  Col,
  Input,
  InputNumber,
  Modal,
  Row,
  Select,
  Space,
  Spin,
  Switch,
  Typography,
  message,
} from "antd";
import { useState } from "react";
import {
  type ConfigAction,
  type ConfigFields,
  type ProjectConfig,
  changeProjectConfig,
  getProjectConfig,
} from "../../../api/admin/projectConfig";
import { Form } from "../../../components/Form";
import { t } from "../../../i18n";
import { reportFormValidation } from "../../../utils/diagnostics";

const queryKey = ["project-config"];

function sections() {
  return [
    {
      title: t("后台服务"),
      fields: [
        ["server.binding", t("监听 IP")],
        ["server.port", t("监听端口")],
        ["auth.jwt.expiration", t("登录令牌有效期（秒）")],
      ],
    },
    {
      title: t("日志"),
      fields: [
        ["logger.enable", t("启用日志")],
        ["logger.level", t("日志级别")],
        ["logger.format", t("日志格式")],
        ["logger.pretty_backtrace", t("格式化错误堆栈")],
      ],
    },
    {
      title: t("数据库连接池"),
      fields: [
        ["database.min_connections", t("最小连接数")],
        ["database.max_connections", t("最大连接数")],
        ["database.enable_logging", t("记录 SQL 日志")],
        ["database.connect_timeout", t("连接超时（毫秒）")],
        ["database.acquire_timeout", t("获取连接超时（毫秒）")],
        ["database.idle_timeout", t("空闲超时（毫秒）")],
      ],
    },
    {
      title: t("博客服务与默认站点初始配置"),
      fields: [
        ["settings.blog.enabled", t("启用默认博客")],
        ["settings.blog.mode", t("运行方式")],
        ["settings.blog.binding", t("监听 IP")],
        ["settings.blog.port", t("监听端口")],
        ["settings.blog.public_url", t("博客公开地址")],
      ],
    },
    {
      title: "SMTP",
      fields: [
        ["mailer.smtp.enable", t("启用 SMTP")],
        ["mailer.smtp.port", t("端口")],
        ["mailer.smtp.secure", t("启用 TLS")],
      ],
    },
  ];
}

function control(key: string, value: ConfigFields[string]) {
  if (typeof value === "boolean") return <Switch />;
  if (typeof value === "number")
    return (
      <InputNumber
        precision={0}
        min={
          key.endsWith(".min_connections") || key.endsWith(".idle_timeout")
            ? 0
            : 1
        }
        max={key.endsWith(".port") ? 65535 : undefined}
        style={{ width: "100%" }}
      />
    );
  if (key === "settings.blog.mode")
    return (
      <Select
        options={[
          { value: "integrated", label: t("随后台启动") },
          { value: "standalone", label: t("独立运行") },
        ]}
      />
    );
  if (key === "logger.level" || key === "logger.format") {
    const choices =
      key === "logger.level"
        ? ["off", "error", "warn", "info", "debug", "trace"]
        : ["compact", "pretty", "json"];
    return (
      <Select options={choices.map((value) => ({ value, label: value }))} />
    );
  }
  return <Input autoComplete="off" />;
}

export function ProjectConfigPanel() {
  const query = useQuery({
    queryKey,
    queryFn: getProjectConfig,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
    gcTime: 0,
  });
  if (query.isLoading) return <Spin />;
  if (!query.data)
    return <Button onClick={() => query.refetch()}>{t("重试")}</Button>;
  return (
    <Editor
      key={query.data.revision}
      file={query.data}
      refresh={() => query.refetch()}
      refreshing={query.isFetching}
    />
  );
}

function Editor({
  file,
  refresh,
  refreshing,
}: { file: ProjectConfig; refresh: () => void; refreshing: boolean }) {
  const [form] = Form.useForm<ConfigFields>();
  const [dirty, setDirty] = useState(false);
  const [restarting, setRestarting] = useState(false);
  const cache = useQueryClient();
  const mutation = useMutation({
    mutationFn: changeProjectConfig,
    onSuccess: (data, { action }) => {
      if (action === "restart" || action === "save_and_restart") {
        setRestarting(true);
        return;
      }
      setDirty(false);
      cache.setQueryData(queryKey, data);
      message.success(
        action === "restore"
          ? t("已还原上一个版本，重启后生效")
          : t("配置已保存，重启后生效"),
      );
    },
  });
  function changed(values: ConfigFields) {
    return Object.fromEntries(
      Object.entries(values).filter(
        ([key, value]) => file.values[key] !== value,
      ),
    );
  }
  async function submit(action: ConfigAction) {
    const changes =
      action === "restore" || action === "restart"
        ? {}
        : changed(await form.validateFields());
    const restart = action === "restart" || action === "save_and_restart";
    const replaceTemplate = Object.keys(changes).some((key) =>
      file.templated.includes(key),
    );
    const perform = () =>
      mutation.mutateAsync({ action, revision: file.revision, changes });
    if (action === "save" && !replaceTemplate) {
      mutation.mutate({ action, revision: file.revision, changes });
      return;
    }
    Modal.confirm({
      title: restart
        ? t("确认重启后台服务？")
        : action === "restore"
          ? t("还原上一个配置版本？")
          : t("保存项目配置？"),
      content: (
        <Space direction="vertical">
          {restart && (
            <span>
              {t(
                "重启会断开当前请求与远程连接。修改监听地址或端口后，请使用新地址访问。",
              )}
            </span>
          )}
          {action === "restore" && (
            <span>{t("当前配置将备份，还原后需重启服务。")}</span>
          )}
          {replaceTemplate && (
            <span>
              {t("修改的环境变量模板将替换为固定值，未修改的模板保持原样。")}
            </span>
          )}
        </Space>
      ),
      okText: restart ? t("确认重启") : t("确定"),
      cancelText: t("取消"),
      onOk: perform,
    });
  }
  if (restarting)
    return (
      <Alert
        type="info"
        showIcon
        message={t("已提交重启请求")}
        description={t("请稍后刷新。若更改了监听端口，请使用新端口访问。")}
        action={
          <Button onClick={() => location.reload()}>{t("刷新页面")}</Button>
        }
      />
    );
  const busy = refreshing || mutation.isPending;
  return (
    <Form
      form={form}
      layout="vertical"
      initialValues={file.values}
      onValuesChange={(_, all) =>
        setDirty(Object.keys(changed(all)).length > 0)
      }
    >
      <Space direction="vertical" size="middle" style={{ width: "100%" }}>
        <Space wrap>
          <Typography.Text code>{file.file}</Typography.Text>
          <Button
            icon={<ReloadOutlined />}
            loading={refreshing}
            disabled={busy}
            onClick={() => {
              const reload = () => {
                form.resetFields();
                setDirty(false);
                refresh();
              };
              if (dirty)
                Modal.confirm({ title: t("放弃未保存的修改？"), onOk: reload });
              else reload();
            }}
          >
            {t("刷新")}
          </Button>
          <Button
            disabled={!file.can_restore || dirty || busy}
            onClick={() => submit("restore")}
          >
            {t("还原上版")}
          </Button>
          <Button
            disabled={!dirty || busy}
            loading={mutation.isPending}
            onClick={() => submit("save").catch(reportFormValidation)}
          >
            {t("仅保存")}
          </Button>
          <Button
            type="primary"
            disabled={busy}
            onClick={() =>
              submit(dirty ? "save_and_restart" : "restart").catch(
                reportFormValidation,
              )
            }
          >
            {dirty ? t("保存并重启") : t("重启服务")}
          </Button>
        </Space>
        {file.pending.length > 0 && (
          <Alert
            type="warning"
            showIcon
            message={t(
              "有 {0} 项配置与运行值不同，重启后生效。启动参数可覆盖文件设置。",
              file.pending.length,
            )}
          />
        )}
        {sections().map((section) => {
          const visible = section.fields.filter(([key]) =>
            Object.hasOwn(file.values, key),
          );
          if (!visible.length) return null;
          return (
            <Card key={section.title} size="small" title={section.title}>
              <Row gutter={20}>
                {visible.map(([key, label]) => (
                  <Col key={key} xs={24} sm={12} xl={8}>
                    <Form.Item
                      name={key}
                      label={label}
                      tooltip={key}
                      rules={[{ required: true }]}
                      valuePropName={
                        typeof file.values[key] === "boolean"
                          ? "checked"
                          : "value"
                      }
                      extra={
                        file.pending.includes(key)
                          ? t("待重启")
                          : file.templated.includes(key)
                            ? t("来自环境变量模板")
                            : undefined
                      }
                      style={{ marginBottom: 12 }}
                    >
                      {control(key, file.values[key])}
                    </Form.Item>
                  </Col>
                ))}
              </Row>
            </Card>
          );
        })}
      </Space>
    </Form>
  );
}

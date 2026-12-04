import {
  CopyOutlined,
  DeleteOutlined,
  ExportOutlined,
  GlobalOutlined,
  LockOutlined,
  PlusOutlined,
} from "@ant-design/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Alert,
  Button,
  Card,
  Checkbox,
  Input,
  Select,
  Space,
  Switch,
  Tag,
  Typography,
  message,
} from "antd";
import { useEffect } from "react";
import {
  type RemoteAudioQualityKey,
  type SaveRemoteAudioPublicSettings,
  fetchRemoteAudioPublicSettings,
  updateRemoteAudioPublicSettings,
} from "../../../api/admin/remoteAudio";
import { parsePublicRadioUrl } from "../../../api/publicRemoteAudio";
import { Form } from "../../../components/Form";
import { PermissionButton } from "../../../components/admin/PermissionButton";
import { t } from "../../../i18n";
import { reportError } from "../../../utils/diagnostics";

const QUERY_KEY = ["admin-remote-audio-public-settings"];

type FormValues = SaveRemoteAudioPublicSettings & {
  clear_password: boolean;
  defaultStationIndex: number;
};

export function PublicAudioSettingsCard() {
  const [form] = Form.useForm<FormValues>();
  const queryClient = useQueryClient();
  const query = useQuery({
    queryKey: QUERY_KEY,
    queryFn: fetchRemoteAudioPublicSettings,
  });
  const slug = Form.useWatch("slug", form) || "radio";
  const enabled = Form.useWatch("enabled", form) ?? false;
  const clearPassword = Form.useWatch("clear_password", form) ?? false;
  const stations = Form.useWatch("stations", form) ?? [];
  const publicUrl = `${window.location.origin}/radio/${slug.trim() || "radio"}`;

  useEffect(() => {
    if (!query.data) return;
    form.setFieldsValue({
      enabled: query.data.enabled,
      slug: query.data.slug,
      title: query.data.title,
      subtitle: query.data.subtitle,
      default_quality: query.data.default_quality,
      password: "",
      clear_password: false,
      stations: query.data.stations ?? [],
      defaultStationIndex: query.data.default_station_url
        ? (query.data.stations ?? []).findIndex(
            (station) => station.url === query.data.default_station_url,
          ) + 1
        : 0,
    });
  }, [form, query.data]);

  const save = useMutation({
    mutationFn: updateRemoteAudioPublicSettings,
    onSuccess: (settings) => {
      queryClient.setQueryData(QUERY_KEY, settings);
      form.setFieldsValue({ password: "", clear_password: false });
      message.success(t("公开收听页面设置已保存"));
    },
    onError: (error) =>
      reportError(
        error instanceof Error ? error.message : t("保存失败"),
        error,
      ),
  });

  return (
    <Card
      className="remote-audio-card remote-audio-public-settings"
      bordered={false}
      loading={query.isLoading}
      title={
        <Space>
          <GlobalOutlined />
          <span>{t("公开收听页面")}</span>
          {enabled ? (
            <Tag color="green">{t("已开放")}</Tag>
          ) : (
            <Tag>{t("未开放")}</Tag>
          )}
        </Space>
      }
    >
      <Alert
        type="info"
        showIcon
        className="remote-audio-alert"
        message={t(
          "无需登录即可打开独立的电台式收听页。访问密码默认关闭，设置后只保存不可逆密码哈希。",
        )}
      />
      <Form
        form={form}
        layout="vertical"
        requiredMark={false}
        onFinish={({ defaultStationIndex, ...values }) =>
          save.mutate({
            ...values,
            password: values.password?.trim() || undefined,
            default_station_url:
              values.stations?.[defaultStationIndex - 1]?.url.trim() ?? "",
          })
        }
      >
        <div className="remote-audio-public-head">
          <Form.Item name="enabled" valuePropName="checked" noStyle>
            <Switch />
          </Form.Item>
          <div>
            <strong>{t("允许公开访问")}</strong>
            <Typography.Paragraph type="secondary">
              {t("关闭后公开链接立即失效，正在收听的公开连接也会断开")}
            </Typography.Paragraph>
          </div>
        </div>
        <div className="remote-audio-public-grid">
          <Form.Item
            name="slug"
            label={t("自定义 URL")}
            extra={t("支持字母、数字、短横线和下划线")}
            rules={[{ required: true, message: t("请输入公开地址标识") }]}
          >
            <Input addonBefore="/radio/" placeholder="my-radio" />
          </Form.Item>
          <Form.Item name="default_quality" label={t("默认音质")}>
            <Select
              options={
                [
                  { value: "high", label: t("高音质") },
                  { value: "standard", label: t("标准") },
                  { value: "low", label: t("省流") },
                ] satisfies { value: RemoteAudioQualityKey; label: string }[]
              }
            />
          </Form.Item>
          <Form.Item
            name="title"
            label={t("页面标题")}
            rules={[{ required: true, message: t("请输入页面标题") }]}
          >
            <Input maxLength={80} placeholder={t("此刻正在播放")} />
          </Form.Item>
          <Form.Item
            name="subtitle"
            label={t("页面副标题")}
            rules={[{ required: true, message: t("请输入页面副标题") }]}
          >
            <Input maxLength={160} placeholder={t("来自这台设备的实时声音")} />
          </Form.Item>
        </div>
        <div className="remote-audio-password-row">
          <Form.Item
            name="password"
            label={
              <Space>
                <LockOutlined />
                <span>{t("访问密码（可选）")}</span>
                {query.data?.has_password ? (
                  <Tag color="gold">{t("已设置")}</Tag>
                ) : (
                  <Tag>{t("无密码")}</Tag>
                )}
              </Space>
            }
            extra={
              query.data?.has_password
                ? t("留空表示保持当前密码")
                : t("默认无需密码，留空即可")
            }
          >
            <Input.Password
              disabled={clearPassword}
              maxLength={128}
              autoComplete="new-password"
              placeholder={t("输入新访问密码")}
            />
          </Form.Item>
          {query.data?.has_password ? (
            <Form.Item name="clear_password" valuePropName="checked">
              <Checkbox>{t("移除访问密码")}</Checkbox>
            </Form.Item>
          ) : null}
        </div>
        <section className="remote-audio-station-settings">
          <Typography.Title level={5}>{t("外部收听电台")}</Typography.Title>
          <Typography.Paragraph type="secondary">
            {t(
              "添加其他电脑的公开收听链接。听众需要能直接访问该地址；汇总页使用 HTTPS 时，外部电台也要使用 HTTPS。各电台的密码由听众在切换后单独输入。",
            )}
          </Typography.Paragraph>
          <Form.List name="stations">
            {(fields, { add, remove }) => (
              <>
                {fields.map((field) => (
                  <div className="remote-audio-station-row" key={field.key}>
                    <Form.Item
                      name={[field.name, "name"]}
                      label={t("电台名称")}
                      rules={[{ required: true, whitespace: true }]}
                    >
                      <Input maxLength={80} />
                    </Form.Item>
                    <Form.Item
                      name={[field.name, "url"]}
                      label={t("公开链接")}
                      rules={[
                        {
                          validator: (_, value: string | undefined) =>
                            parsePublicRadioUrl(value?.trim() ?? "")
                              ? Promise.resolve()
                              : Promise.reject(
                                  new Error(t("请输入完整的公开收听链接")),
                                ),
                        },
                      ]}
                    >
                      <Input
                        maxLength={2048}
                        placeholder="https://example.com/radio/my-radio"
                      />
                    </Form.Item>
                    <Button
                      type="text"
                      danger
                      icon={<DeleteOutlined />}
                      aria-label={t("删除电台")}
                      onClick={() => {
                        const selected =
                          form.getFieldValue("defaultStationIndex") ?? 0;
                        const removed = field.name + 1;
                        remove(field.name);
                        form.setFieldValue(
                          "defaultStationIndex",
                          selected === removed
                            ? 0
                            : selected > removed
                              ? selected - 1
                              : selected,
                        );
                      }}
                    />
                  </div>
                ))}
                <Button
                  icon={<PlusOutlined />}
                  disabled={fields.length >= 20}
                  onClick={() => add({ name: "", url: "" })}
                >
                  {t("添加电台")}
                </Button>
              </>
            )}
          </Form.List>
          <Form.Item
            className="remote-audio-default-station"
            name="defaultStationIndex"
            initialValue={0}
            label={t("默认电台")}
            extra={t(
              "访客打开公开收听页时，优先显示这个电台，仍由访客点击播放。",
            )}
            rules={[
              {
                validator: (_, index: number) =>
                  index === 0 ||
                  parsePublicRadioUrl(stations[index - 1]?.url?.trim() ?? "")
                    ? Promise.resolve()
                    : Promise.reject(
                        new Error(t("请选择已填写有效地址的默认电台")),
                      ),
              },
            ]}
          >
            <Select
              options={[
                { value: 0, label: t("本机声音") },
                ...stations.map((station, index) => ({
                  value: index + 1,
                  label: station?.name?.trim() || t("外部电台 {0}", index + 1),
                  disabled: !parsePublicRadioUrl(station?.url?.trim() ?? ""),
                })),
              ]}
            />
          </Form.Item>
        </section>
        <div className="remote-audio-public-url">
          <div>
            <Typography.Text type="secondary">{t("公开链接")}</Typography.Text>
            <code>{publicUrl}</code>
          </div>
          <Space wrap>
            <Button
              icon={<CopyOutlined />}
              onClick={() => {
                void navigator.clipboard.writeText(publicUrl);
                message.success(t("链接已复制"));
              }}
            >
              {t("复制")}
            </Button>
            <Button
              icon={<ExportOutlined />}
              disabled={!enabled}
              onClick={() =>
                window.open(publicUrl, "_blank", "noopener,noreferrer")
              }
            >
              {t("打开页面")}
            </Button>
            <PermissionButton
              type="primary"
              htmlType="submit"
              permission="system:remote_audio:listen"
              loading={save.isPending}
            >
              {t("保存设置")}
            </PermissionButton>
          </Space>
        </div>
      </Form>
    </Card>
  );
}

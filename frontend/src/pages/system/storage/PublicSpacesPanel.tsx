import {
  DeleteOutlined,
  EditOutlined,
  FolderOpenOutlined,
  PictureOutlined,
  PlusOutlined,
  ReloadOutlined,
  TeamOutlined,
} from "@ant-design/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Alert,
  Badge,
  Button,
  Card,
  Checkbox,
  Empty,
  Form,
  Input,
  InputNumber,
  Modal,
  Popconfirm,
  Segmented,
  Select,
  Space,
  Spin,
  Switch,
  Tooltip,
  Typography,
  message,
} from "antd";
import { useState } from "react";
import {
  type PublicSpace,
  type SaveSpace,
  type ShareTarget,
  type SpaceKind,
  type SpacePermissions,
  fetchPublicSpaces,
  fetchShareTargets,
  publicLinks,
  removeSpace,
  saveSpace,
} from "../../../api/admin/publicSpaces";
import { DirectLink } from "../../../components/admin/DirectLink";
import { t } from "../../../i18n";
import { createClientId } from "../../../utils/clientId";

const kinds = [
  { value: "chat", label: t("公共群组"), icon: <TeamOutlined /> },
  { value: "library", label: t("素材库"), icon: <PictureOutlined /> },
  { value: "files", label: t("文件管理"), icon: <FolderOpenOutlined /> },
];
function operations(kind: SpaceKind): [keyof SpacePermissions, string][] {
  return kind === "chat"
    ? [
        ["chat_images", t("发送图片")],
        ["chat_files", t("发送文件")],
      ]
    : [
        ["upload", t("上传")],
        ["create", t("新建")],
        ["edit", t("编辑文本")],
        ["rename", t("重命名")],
        ["delete", t("删除")],
      ];
}
const queryKey = ["admin-public-spaces"];
type Values = SaveSpace & { locked: boolean; dedicated: boolean };
function Editor({
  current,
  targets,
  close,
}: { current?: PublicSpace; targets: ShareTarget[]; close: () => void }) {
  const [form] = Form.useForm<Values>();
  const kind: SpaceKind =
    Form.useWatch("kind", form) ?? current?.kind ?? "chat";
  const locked = Form.useWatch("locked", form);
  const dedicated = Form.useWatch("dedicated", form);
  const uploading = Form.useWatch(["permissions", "upload"], form);
  const includePrivate = Form.useWatch("include_private", form);
  const client = useQueryClient();
  const save = useMutation({
    mutationFn: (values: Values) => {
      const payload: SaveSpace = {
        permissions: {
          ...Object.fromEntries(
            operations(values.kind).map(([key]) => [
              key,
              values.permissions?.[key] === true,
            ]),
          ),
          auto_publish:
            values.kind !== "chat" &&
            !!values.permissions?.upload &&
            !!values.permissions.auto_publish,
        },
        name: values.name.trim(),
        kind: values.kind,
        slug: values.slug,
        enabled: values.enabled,
        on_main: values.on_main,
        port: values.dedicated ? values.port : null,
        target: values.kind === "chat" ? "" : values.target,
        include_private: values.kind !== "chat" && values.include_private,
        password: values.locked ? values.password || undefined : undefined,
        clear_password: !values.locked,
      };
      return saveSpace(payload, current?.id);
    },
    onSuccess: () => {
      void client.invalidateQueries({ queryKey });
      message.success(t("保存成功"));
      close();
    },
  });
  const required = { required: true, message: t("请填写此项") };
  return (
    <Modal
      open
      title={current ? t("编辑公共入口") : t("新建公共入口")}
      okText={t("保存")}
      confirmLoading={save.isPending}
      onOk={() => form.submit()}
      onCancel={close}
      maskClosable={false}
      width={540}
    >
      <Form
        form={form}
        layout="vertical"
        onFinish={(v) => save.mutate(v)}
        initialValues={{
          kind: "chat",
          enabled: true,
          on_main: true,
          include_private: false,
          slug: createClientId("share")
            .toLowerCase()
            .replace(/[^a-z0-9_-]/g, "")
            .slice(0, 22),
          ...current,
          permissions: current?.permissions ?? { auto_publish: true },
          locked: !!current?.protected,
          dedicated: !!current?.port,
        }}
      >
        <Form.Item name="kind">
          <Segmented
            block
            disabled={!!current}
            options={kinds}
            onChange={() => {
              form.setFieldsValue({
                target: undefined,
                permissions: Object.fromEntries(
                  operations("chat")
                    .concat(operations("files"))
                    .map(([k]) => [k, false])
                    .concat([["auto_publish", true]]),
                ),
                include_private: false,
              });
            }}
          />
        </Form.Item>
        <Form.Item
          name="name"
          label={t("名称")}
          rules={[{ ...required, whitespace: true }]}
        >
          <Input maxLength={64} autoComplete="off" />
        </Form.Item>
        {kind !== "chat" && (
          <>
            <Form.Item
              name="target"
              label={kind === "files" ? t("文件管理根目录") : t("存储桶")}
              rules={[required]}
            >
              <Select
                showSearch
                optionFilterProp="label"
                options={targets.filter((v) => v.kind === kind)}
              />
            </Form.Item>
            <Form.Item
              name="include_private"
              valuePropName="checked"
              label={t("包含私有文件")}
            >
              <Switch />
            </Form.Item>
            <Alert
              type={includePrivate ? "warning" : "info"}
              showIcon
              style={{ marginBottom: 16 }}
              message={
                includePrivate
                  ? t(
                      "访客可下载此存储中现有及将来的私有文件，请确认分享范围。",
                    )
                  : t("展示公开文件及此入口新增的内容。")
              }
            />
          </>
        )}
        <Form.Item label={t("访客权限")}>
          <Space wrap>
            {operations(kind).map(([key, label]) => (
              <Form.Item
                key={key}
                name={["permissions", key]}
                valuePropName="checked"
                noStyle
              >
                <Checkbox>{label}</Checkbox>
              </Form.Item>
            ))}
          </Space>
        </Form.Item>
        {kind !== "chat" && uploading && (
          <Form.Item
            name={["permissions", "auto_publish"]}
            valuePropName="checked"
            label={t("上传后默认公开链接")}
            extra={t(
              "持有链接的人无需入口密码即可访问。关闭仅影响之后的上传。",
            )}
          >
            <Switch />
          </Form.Item>
        )}
        <Form.Item
          name="slug"
          label={t("访问后缀")}
          rules={[
            required,
            {
              pattern: /^[a-z0-9_-]{1,64}$/,
              message: t("仅限小写字母、数字、短横线和下划线"),
            },
          ]}
        >
          <Input addonBefore="/public/share/" maxLength={64} />
        </Form.Item>
        <div style={{ display: "flex", gap: 24, flexWrap: "wrap" }}>
          <Form.Item
            name="on_main"
            label={t("主站访问")}
            valuePropName="checked"
            dependencies={["dedicated"]}
            rules={[
              {
                validator: (_, value) =>
                  value || form.getFieldValue("dedicated")
                    ? Promise.resolve()
                    : Promise.reject(new Error(t("请选择访问方式"))),
              },
            ]}
          >
            <Switch />
          </Form.Item>
          <Form.Item
            name="dedicated"
            label={t("独立端口")}
            valuePropName="checked"
          >
            <Switch />
          </Form.Item>
          <Form.Item
            name="locked"
            label={t("访问密码")}
            valuePropName="checked"
          >
            <Switch />
          </Form.Item>
          <Form.Item name="enabled" label={t("启用")} valuePropName="checked">
            <Switch />
          </Form.Item>
        </div>
        {dedicated && (
          <Form.Item
            name="port"
            label={t("HTTP 端口")}
            rules={[required, { type: "integer", min: 1024, max: 65535 }]}
          >
            <InputNumber placeholder="1024 – 65535" style={{ width: "100%" }} />
          </Form.Item>
        )}
        {locked && (
          <Form.Item
            name="password"
            label={t("访问密码")}
            rules={[
              {
                required: !current?.protected,
                min: 4,
                max: 128,
                message: t("请设置 4 至 128 位访问密码"),
              },
            ]}
          >
            <Input.Password
              autoComplete="new-password"
              maxLength={128}
              placeholder={
                current?.protected ? t("留空保持原密码") : t("请输入访问密码")
              }
            />
          </Form.Item>
        )}
      </Form>
    </Modal>
  );
}

export function PublicSpacesPanel() {
  const client = useQueryClient();
  const spaces = useQuery({ queryKey, queryFn: fetchPublicSpaces });
  const targets = useQuery({
    queryKey: ["admin-share-targets"],
    queryFn: fetchShareTargets,
  });
  const [editing, setEditing] = useState<PublicSpace | null>();
  const remove = useMutation({
    mutationFn: removeSpace,
    onSuccess: () => {
      void client.invalidateQueries({ queryKey });
      message.success(t("删除成功"));
    },
  });
  return (
    <Space direction="vertical" size="middle" className="full-width">
      <Space>
        <Button
          type="primary"
          icon={<PlusOutlined />}
          onClick={() => setEditing(null)}
        >
          {t("新建公共入口")}
        </Button>
        <Button
          icon={<ReloadOutlined />}
          loading={spaces.isFetching}
          onClick={() => {
            void spaces.refetch();
            void targets.refetch();
          }}
        >
          {t("刷新")}
        </Button>
      </Space>
      <Spin spinning={spaces.isLoading}>
        {!spaces.data?.length && !spaces.isLoading && (
          <Empty description={t("暂无公共入口")} />
        )}
        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fit,minmax(min(100%,380px),1fr))",
            gap: 16,
          }}
        >
          {spaces.data?.map((s) => {
            const kind = kinds.find((k) => k.value === s.kind);
            const target = targets.data?.find(
              (o) => o.kind === s.kind && o.value === s.target,
            );
            const failed = s.enabled && !!s.port && !s.listening;
            return (
              <Card
                size="small"
                key={s.id}
                title={
                  <>
                    {kind?.icon} {s.name}
                  </>
                }
                extra={
                  <Space size={4}>
                    <Tooltip title={t("编辑")}>
                      <Button
                        type="text"
                        aria-label={t("编辑")}
                        icon={<EditOutlined />}
                        onClick={() => setEditing(s)}
                      />
                    </Tooltip>
                    <Popconfirm
                      title={
                        s.kind === "chat"
                          ? t("删除群组及全部聊天记录？")
                          : t("删除此入口？存储中的文件将保留。")
                      }
                      onConfirm={() => remove.mutateAsync(s.id)}
                    >
                      <Button
                        type="text"
                        danger
                        icon={<DeleteOutlined />}
                        aria-label={t("删除")}
                      />
                    </Popconfirm>
                  </Space>
                }
              >
                <Space direction="vertical" size={8} className="full-width">
                  <Space wrap split="·">
                    <Badge
                      status={
                        !s.enabled ? "default" : failed ? "error" : "success"
                      }
                      text={
                        !s.enabled
                          ? t("已停用")
                          : failed
                            ? t("端口监听失败")
                            : t("已启用")
                      }
                    />
                    {kind?.label}
                    {s.protected ? t("需要密码") : t("免密访问")}
                    {s.include_private ? (
                      <Typography.Text type="warning">
                        {t("包含私有文件")}
                      </Typography.Text>
                    ) : null}
                  </Space>
                  <Typography.Text type="secondary">
                    {operations(s.kind)
                      .filter(([key]) => s.permissions?.[key])
                      .map(([, label]) => label)
                      .join(" · ") ||
                      (s.kind === "chat" ? t("仅文字") : t("只读"))}
                  </Typography.Text>
                  {s.kind !== "chat" && (
                    <Typography.Text type="secondary">
                      {target?.label ?? s.target}
                    </Typography.Text>
                  )}
                  {publicLinks(s).map((link) => (
                    <div
                      key={link}
                      style={{
                        display: "flex",
                        gap: 6,
                        flexWrap: "wrap",
                        alignItems: "center",
                      }}
                    >
                      <Typography.Text
                        copyable={{
                          text: link,
                          tooltips: [t("仅复制地址"), t("已复制")],
                        }}
                        style={{ overflowWrap: "anywhere" }}
                      >
                        <Typography.Link
                          disabled={
                            !s.enabled || (failed && link.endsWith("/"))
                          }
                          href={link}
                          target="_blank"
                          rel="noreferrer"
                        >
                          {link}
                        </Typography.Link>
                      </Typography.Text>
                      {s.enabled &&
                        s.protected &&
                        !(failed && link.endsWith("/")) && (
                          <DirectLink
                            link={link}
                            resource={{ spaceId: s.id }}
                          />
                        )}
                    </div>
                  ))}
                </Space>
              </Card>
            );
          })}
        </div>
      </Spin>
      {editing !== undefined && (
        <Editor
          current={editing ?? undefined}
          targets={targets.data ?? []}
          close={() => setEditing(undefined)}
        />
      )}
    </Space>
  );
}

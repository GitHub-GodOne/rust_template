import { LinkOutlined } from "@ant-design/icons";
import { useMutation } from "@tanstack/react-query";
import {
  Button,
  Checkbox,
  Empty,
  Input,
  Modal,
  Space,
  Tooltip,
  Typography,
} from "antd";
import { useState } from "react";
import { type ApiResponse, unwrap } from "../../../api/auth";
import { apiClient } from "../../../api/client";
import { t } from "../../../i18n";
import { copyText } from "../../../utils/copyText";

type Candidate = { key: string; name: string };
type Props = { items: Candidate[]; refresh: () => void } & (
  | { kind: "files"; root: string }
  | { kind: "library"; bucket: number }
);

export function BatchPublish(props: Props) {
  const [open, setOpen] = useState(false);
  const [selected, setSelected] = useState<string[]>([]);
  const [filter, setFilter] = useState("");
  const visible = props.items.filter((item) =>
    item.name.toLowerCase().includes(filter.toLowerCase().trim()),
  );
  const keys = new Set(selected);
  const checked = visible.filter((item) => keys.has(item.key)).length;
  const all = visible.length > 0 && checked === visible.length;
  const save = useMutation({
    mutationFn: async () => {
      const payload =
        props.kind === "files"
          ? { kind: props.kind, root_key: props.root, paths: selected }
          : {
              kind: props.kind,
              bucket_id: props.bucket,
              ids: selected.map(Number),
            };
      const result = unwrap(
        (
          await apiClient.post<ApiResponse<{ links: string[] }>>(
            "/admin/public-links/publish",
            payload,
          )
        ).data,
      );
      return result.links
        .map((link) => new URL(link, location.origin).href)
        .join("\n");
    },
    onSuccess: () => props.refresh(),
  });
  const close = () => {
    if (!save.isPending) setOpen(false);
  };
  const title = t("批量开放公共链接");
  return (
    <>
      <Tooltip title={title}>
        <Button
          size="small"
          type="text"
          aria-label={title}
          icon={<LinkOutlined />}
          onClick={() => {
            save.reset();
            setSelected([]);
            setFilter("");
            setOpen(true);
          }}
        >
          <span className="finder-action-label">{t("批量开放")}</span>
        </Button>
      </Tooltip>
      <Modal
        open={open}
        title={save.data ? t("已生成公开链接") : title}
        onCancel={close}
        okText={
          save.data ? t("复制全部链接") : t("确认开放（{0}）", selected.length)
        }
        cancelText={save.data ? t("关闭") : t("取消")}
        onOk={() => (save.data ? void copyText(save.data) : save.mutate())}
        confirmLoading={save.isPending}
        okButtonProps={{ disabled: !selected.length || selected.length > 200 }}
      >
        {save.data ? (
          <Input.TextArea
            readOnly
            autoSize={{ minRows: 3, maxRows: 10 }}
            value={save.data}
          />
        ) : (
          <Space direction="vertical" size={12} style={{ width: "100%" }}>
            <Typography.Text type="secondary">
              {t(
                "选择当前列表中的私有文件。开放后，持有链接的人无需登录即可访问。",
              )}
            </Typography.Text>
            <Input
              allowClear
              placeholder={t("搜索文件名")}
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
            />
            <Checkbox
              checked={all}
              indeterminate={!all && checked > 0}
              disabled={save.isPending || !visible.length}
              onChange={() => {
                for (const item of visible) {
                  if (all) keys.delete(item.key);
                  else if (keys.size < 200) keys.add(item.key);
                }
                setSelected([...keys]);
              }}
            >
              {t("全选（最多 200 个）")}
            </Checkbox>
            <div
              style={{
                maxHeight: "min(42vh,360px)",
                overflowY: "auto",
                overflowWrap: "anywhere",
              }}
            >
              {!visible.length ? (
                <Empty
                  image={Empty.PRESENTED_IMAGE_SIMPLE}
                  description={t("没有可开放的文件")}
                />
              ) : (
                visible.map((item) => (
                  <div style={{ paddingBlock: 7 }} key={item.key}>
                    <Checkbox
                      checked={keys.has(item.key)}
                      disabled={
                        save.isPending ||
                        (!keys.has(item.key) && keys.size >= 200)
                      }
                      onChange={(e) => {
                        if (e.target.checked) keys.add(item.key);
                        else keys.delete(item.key);
                        setSelected([...keys]);
                      }}
                    >
                      {item.name}
                    </Checkbox>
                  </div>
                ))
              )}
            </div>
          </Space>
        )}
      </Modal>
    </>
  );
}

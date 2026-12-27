import {
  CloudDownloadOutlined,
  CloudUploadOutlined,
  DeleteOutlined,
  EditOutlined,
  ExclamationCircleOutlined,
  EyeOutlined,
  FileAddOutlined,
  FileTextOutlined,
  FolderOpenOutlined,
  FolderOutlined,
  HddOutlined,
  LinkOutlined,
  PlusOutlined,
  ReloadOutlined,
  SaveOutlined,
} from "@ant-design/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Button,
  Dropdown,
  Empty,
  Input,
  Modal,
  Segmented,
  Space,
  Spin,
  Switch,
  Tag,
  Tooltip,
  Typography,
  message,
} from "antd";
import type { MenuProps } from "antd";
import type { DataNode } from "antd/es/tree";
import {
  type Key,
  Suspense,
  lazy,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  type FileRootRecord,
  type ManagedFileRecord,
  createFileFolder,
  createManagedFile,
  deleteManagedFile,
  downloadManagedFile,
  fetchFileBrowser,
  fetchFileRoots,
  fetchManagedFileContent,
  previewManagedFile,
  renameManagedFile,
  updateManagedFileAccess,
  updateManagedFileContent,
  uploadManagedFile,
} from "../../../api/admin/files";
import { Form } from "../../../components/Form";
import {
  DirectLink,
  copyDirectLink,
} from "../../../components/admin/DirectLink";
import { PermissionButton } from "../../../components/admin/PermissionButton";
import { BatchPublish } from "../../../components/admin/finder/BatchPublish";
import { FinderItems } from "../../../components/admin/finder/FinderItems";
import {
  FinderProgress,
  FinderShell,
  FinderSidebarItem,
  FinderSidebarSection,
  FinderTree,
} from "../../../components/admin/finder/FinderShell";
import { FinderUploadArea } from "../../../components/admin/finder/FinderUploadArea";
import {
  type FinderItem,
  finderKindOf,
  parentPathOf,
} from "../../../components/admin/finder/finderModel";
import {
  useFinderHistory,
  useFinderView,
} from "../../../components/admin/finder/useFinderHistory";
import { useFinderUpload } from "../../../components/admin/finder/useFinderUpload";
import { t } from "../../../i18n";
import { useAuthStore } from "../../../stores/auth";
import { copyText } from "../../../utils/copyText";
import { reportError } from "../../../utils/diagnostics";
import { decodeTextBlob } from "../../../utils/textEncoding";
import {
  lastStorage,
  rememberStorage,
  useStorageScope,
} from "../storage/lastStorage";
import { fileKind, formatBytes } from "../uploads/uploadTaskManager";

type FolderFormValues = {
  name: string;
};

type FileFormValues = {
  name: string;
  content?: string;
};

type RenameFormValues = {
  name: string;
};

type AccessFormValues = {
  visibility: string;
  password_enabled?: boolean;
  password?: string;
  clear_password?: boolean;
};

const MAX_EDITABLE_FILE_BYTES = 1024 * 1024;
const EDITABLE_TEXT_EXTENSIONS = new Set([
  "bash",
  "c",
  "cc",
  "cfg",
  "cjs",
  "conf",
  "config",
  "dart",
  "ex",
  "exs",
  "fs",
  "fsx",
  "graphql",
  "groovy",
  "ps1",
  "psm1",
  "r",
  "scala",
  "swift",
  "tex",
  "zig",
  "pl",
  "diff",
  "clj",
  "bat",
  "gradle",
  "properties",
  "jsx",
  "conf",
  "jsonc",
  "ndjson",
  "mdx",
  "cpp",
  "cs",
  "css",
  "csv",
  "cts",
  "cxx",
  "dockerignore",
  "editorconfig",
  "env",
  "eslintrc",
  "fish",
  "gitignore",
  "go",
  "h",
  "hpp",
  "htm",
  "html",
  "ini",
  "java",
  "js",
  "json",
  "jsx",
  "kt",
  "kts",
  "less",
  "lock",
  "log",
  "lua",
  "markdown",
  "md",
  "mjs",
  "mts",
  "npmrc",
  "php",
  "prettierrc",
  "properties",
  "py",
  "rb",
  "rs",
  "sass",
  "scss",
  "sh",
  "sql",
  "svelte",
  "svg",
  "toml",
  "ts",
  "tsx",
  "txt",
  "vue",
  "xml",
  "yaml",
  "yml",
  "zsh",
]);
const EDITABLE_TEXT_FILENAMES = new Set([
  "dockerfile",
  "license",
  "makefile",
  "procfile",
  "readme",
]);
const EDITABLE_TEXT_MIME_TYPES = new Set([
  "application/javascript",
  "application/json",
  "application/toml",
  "application/xml",
  "application/x-yaml",
  "application/yaml",
]);

function joinRelativePath(prefix: string, name: string) {
  const cleanName = name.trim().replace(/^\/+|\/+$/g, "");
  if (!cleanName) {
    return prefix;
  }
  return prefix ? `${prefix}/${cleanName}` : cleanName;
}

function parentPath(path: string) {
  const index = path.lastIndexOf("/");
  return index > -1 ? path.slice(0, index) : "";
}

function pathSegments(path: string) {
  const segments = path.split("/").filter(Boolean);
  return segments.map((name, index) => ({
    name,
    path: segments.slice(0, index + 1).join("/"),
  }));
}

function folderTreeNode(folder: ManagedFileRecord): DataNode {
  return {
    key: folder.path,
    title: folder.name,
    icon: <FolderOutlined />,
    isLeaf: false,
  };
}

function applyTreeChildren(
  nodes: DataNode[],
  key: string,
  children: DataNode[],
): DataNode[] {
  return nodes.map((node) => {
    if (String(node.key) === key) {
      return { ...node, children, isLeaf: key !== "" && children.length === 0 };
    }
    return {
      ...node,
      children: node.children
        ? applyTreeChildren(node.children, key, children)
        : node.children,
    };
  });
}

function isTextFile(record: ManagedFileRecord) {
  const mimeType = record.mime_type?.toLowerCase() ?? "";
  const extension = record.extension?.toLowerCase() ?? "";
  return (
    mimeType.startsWith("text/") ||
    ["json", "md", "markdown", "yaml", "yml", "csv", "log"].includes(
      extension,
    ) ||
    isEditableTextFile(record)
  );
}

function isEditableTextFile(record: ManagedFileRecord) {
  if (record.is_dir) {
    return false;
  }
  const mimeType = record.mime_type?.toLowerCase() ?? "";
  const extension = record.extension?.toLowerCase() ?? "";
  return (
    mimeType.startsWith("text/") ||
    EDITABLE_TEXT_MIME_TYPES.has(mimeType) ||
    EDITABLE_TEXT_EXTENSIONS.has(extension) ||
    EDITABLE_TEXT_FILENAMES.has(record.name.toLowerCase())
  );
}

const FileEditor = lazy(() => import("./FileEditor"));
export function FilesPage({
  workspaceRoot,
  initialFile,
  onDirtyChange,
}: {
  workspaceRoot?: FileRootRecord;
  initialFile?: string;
  onDirtyChange?: (dirty: boolean) => void;
} = {}) {
  const [rootKey, setRootKey] = useState<string | undefined>(
    workspaceRoot?.key,
  );
  const [currentPath, setCurrentPath] = useState(() =>
    parentPath(initialFile ?? ""),
  );
  const requestedFile = useRef(initialFile);
  const [keyword, setKeyword] = useState("");
  const [folderModalOpen, setFolderModalOpen] = useState(false);
  const [fileModalOpen, setFileModalOpen] = useState(false);
  const [renaming, setRenaming] = useState<ManagedFileRecord | null>(null);
  const [accessEditing, setAccessEditing] = useState<ManagedFileRecord | null>(
    null,
  );
  const [previewing, setPreviewing] = useState<ManagedFileRecord | null>(null);
  const [previewObjectUrl, setPreviewObjectUrl] = useState<string>();
  const [previewText, setPreviewText] = useState<string>();
  const [previewError, setPreviewError] = useState<string>();
  const [previewLoading, setPreviewLoading] = useState(false);
  const [contentEditing, setContentEditing] =
    useState<ManagedFileRecord | null>(null);
  const [editorContent, setEditorContent] = useState("");
  const [editorOriginalContent, setEditorOriginalContent] = useState("");
  const [editorUpdatedAt, setEditorUpdatedAt] = useState<string>();
  const [editorLoading, setEditorLoading] = useState(false);
  const [view, setView] = useFinderView("files");
  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  const [treeData, setTreeData] = useState<DataNode[]>([]);
  const [expandedTreeKeys, setExpandedTreeKeys] = useState<Key[]>([""]);
  const [folderForm] = Form.useForm<FolderFormValues>();
  const [fileForm] = Form.useForm<FileFormValues>();
  const [renameForm] = Form.useForm<RenameFormValues>();
  const [accessForm] = Form.useForm<AccessFormValues>();
  const editorRequestId = useRef(0);
  const accessPasswordEnabled = Form.useWatch("password_enabled", accessForm);
  const accessVisibility = Form.useWatch("visibility", accessForm);
  const queryClient = useQueryClient();
  const storageScope = useStorageScope();
  const hasPermission = useAuthStore((state) => state.hasPermission);
  const editorByteSize = useMemo(
    () => new TextEncoder().encode(editorContent).length,
    [editorContent],
  );
  const editorDirty = editorContent !== editorOriginalContent;
  useEffect(() => {
    onDirtyChange?.(editorDirty);
  }, [editorDirty, onDirtyChange]);
  const editorOverLimit = editorByteSize > MAX_EDITABLE_FILE_BYTES;

  useEffect(() => {
    return () => {
      if (previewObjectUrl) {
        URL.revokeObjectURL(previewObjectUrl);
      }
    };
  }, [previewObjectUrl]);

  const rootsQuery = useQuery({
    queryKey: ["admin-file-roots"],
    queryFn: fetchFileRoots,
    enabled: !workspaceRoot,
  });
  const roots = useMemo(
    () => (workspaceRoot ? [workspaceRoot] : (rootsQuery.data ?? [])),
    [workspaceRoot, rootsQuery.data],
  );

  useEffect(() => {
    if (workspaceRoot || !rootsQuery.data) return;
    if (rootKey && roots.some((root) => root.key === rootKey)) {
      rememberStorage(storageScope, "root", rootKey);
    } else {
      setRootKey(
        roots.length
          ? lastStorage(
              storageScope,
              "root",
              roots.map((r) => r.key),
              roots[0].key,
            )
          : undefined,
      );
      if (rootKey) {
        setCurrentPath("");
        setSelectedKey(null);
      }
    }
  }, [storageScope, rootKey, roots, rootsQuery.data, workspaceRoot]);

  const selectedRoot = roots.find((root) => root.key === rootKey);

  const browserQuery = useQuery({
    queryKey: ["admin-file-browser", rootKey, currentPath],
    enabled: Boolean(selectedRoot),
    queryFn: () =>
      fetchFileBrowser({
        root_key: rootKey ?? "",
        path: currentPath || undefined,
      }),
  });

  useEffect(() => {
    if (!rootKey) {
      setTreeData([]);
      setExpandedTreeKeys([""]);
      return;
    }
    let cancelled = false;
    fetchFileBrowser({ root_key: rootKey })
      .then((browser) => {
        if (cancelled) {
          return;
        }
        setTreeData([
          {
            key: "",
            title: t("根目录"),
            icon: <FolderOpenOutlined />,
            children: browser.directories.map(folderTreeNode),
          },
        ]);
        setExpandedTreeKeys([""]);
      })
      .catch((error) => {
        if (!cancelled) {
          reportError(
            error instanceof Error ? error.message : t("目录树加载失败"),
            error,
          );
        }
      });
    return () => {
      cancelled = true;
    };
  }, [rootKey]);

  const loadTreeChildren = async (targetPath: string) => {
    if (!rootKey) {
      return;
    }
    const browser = await fetchFileBrowser({
      root_key: rootKey,
      path: targetPath || undefined,
    });
    setTreeData((current) =>
      applyTreeChildren(
        current,
        targetPath,
        browser.directories.map(folderTreeNode),
      ),
    );
  };

  const refreshFiles = () => {
    queryClient.invalidateQueries({ queryKey: ["admin-file-browser"] });
  };

  const createFolderMutation = useMutation({
    mutationFn: (values: FolderFormValues) => {
      if (!rootKey) {
        throw new Error(t("请先选择文件根目录"));
      }
      const path = joinRelativePath(currentPath, values.name);
      if (!path) {
        throw new Error(t("请输入文件夹名称"));
      }
      return createFileFolder({ root_key: rootKey, path });
    },
    onSuccess: () => {
      message.success(t("文件夹已创建"));
      setFolderModalOpen(false);
      folderForm.resetFields();
      refreshFiles();
      loadTreeChildren(currentPath);
    },
    onError: (error) => {
      reportError(
        error instanceof Error ? error.message : t("创建文件夹失败"),
        error,
      );
    },
  });

  const createFileMutation = useMutation({
    mutationFn: (values: FileFormValues) => {
      if (!rootKey) {
        throw new Error(t("请先选择文件根目录"));
      }
      const path = joinRelativePath(currentPath, values.name);
      if (!path) {
        throw new Error(t("请输入文件名称"));
      }
      return createManagedFile({
        root_key: rootKey,
        path,
        content: values.content ?? "",
      });
    },
    onSuccess: (record, values) => {
      const content = values.content ?? "";
      message.success(t("文件已创建"));
      setFileModalOpen(false);
      fileForm.resetFields();
      refreshFiles();
      if (isEditableTextFile(record)) {
        editorRequestId.current += 1;
        setContentEditing(record);
        setEditorContent(content);
        setEditorOriginalContent(content);
        setEditorUpdatedAt(record.updated_at ?? undefined);
        setEditorLoading(false);
      }
    },
    onError: (error) => {
      reportError(
        error instanceof Error ? error.message : t("创建文件失败"),
        error,
      );
    },
  });

  const renameMutation = useMutation({
    mutationFn: (values: RenameFormValues) => {
      if (!rootKey || !renaming) {
        throw new Error(t("请选择文件"));
      }
      return renameManagedFile({
        root_key: rootKey,
        path: renaming.path,
        name: values.name,
      });
    },
    onSuccess: () => {
      message.success(t("文件已重命名"));
      setRenaming(null);
      renameForm.resetFields();
      refreshFiles();
      loadTreeChildren(parentPath(renaming?.path ?? currentPath));
      if (previewing?.path === renaming?.path) {
        closePreview();
      }
    },
    onError: (error) => {
      reportError(
        error instanceof Error ? error.message : t("重命名失败"),
        error,
      );
    },
  });

  const accessMutation = useMutation({
    mutationFn: (values: AccessFormValues) => {
      if (!rootKey || !accessEditing) {
        throw new Error(t("请选择文件"));
      }
      return updateManagedFileAccess({
        root_key: rootKey,
        path: accessEditing.path,
        visibility: values.visibility,
        password:
          values.visibility === "public" && values.password_enabled
            ? values.password?.trim() || null
            : null,
        clear_password:
          values.visibility === "private" ||
          (values.visibility === "public" &&
            !values.password_enabled &&
            accessEditing.requires_password) ||
          values.clear_password,
      });
    },
    onSuccess: (record) => {
      message.success(t("访问设置已保存"));
      setAccessEditing(null);
      accessForm.resetFields();
      refreshFiles();
      if (previewing?.path === record.path) {
        setPreviewing(record);
      }
    },
    onError: (error) => {
      reportError(
        error instanceof Error ? error.message : t("访问设置保存失败"),
        error,
      );
    },
  });

  const updateContentMutation = useMutation({
    mutationFn: (variables: {
      rootKey: string;
      record: ManagedFileRecord;
      content: string;
    }) =>
      updateManagedFileContent({
        root_key: variables.rootKey,
        path: variables.record.path,
        content: variables.content,
        expected_updated_at: editorUpdatedAt,
      }),
    onSuccess: (record, variables) => {
      message.success(t("文件内容已保存"));
      setContentEditing(record);
      setEditorOriginalContent(variables.content);
      setEditorUpdatedAt(record.updated_at ?? undefined);
      refreshFiles();
      if (previewing?.path === record.path) {
        closePreview();
      }
    },
    onError: (error) => {
      reportError(
        error instanceof Error ? error.message : t("文件内容保存失败"),
        error,
      );
    },
  });

  const deleteMutation = useMutation({
    mutationFn: (record: ManagedFileRecord) => {
      if (!rootKey) {
        throw new Error(t("请先选择文件根目录"));
      }
      return deleteManagedFile({ root_key: rootKey, path: record.path });
    },
    onSuccess: (_, record) => {
      message.success(record.is_dir ? t("文件夹已删除") : t("文件已删除"));
      refreshFiles();
      loadTreeChildren(parentPath(record.path));
      if (previewing?.path === record.path) {
        closePreview();
      }
    },
    onError: (error) => {
      reportError(
        error instanceof Error ? error.message : t("删除失败"),
        error,
      );
    },
  });

  const downloadMutation = useMutation({
    mutationFn: (record: ManagedFileRecord) => {
      if (!rootKey) {
        throw new Error(t("请先选择文件根目录"));
      }
      return downloadManagedFile({ root_key: rootKey, path: record.path });
    },
    onSuccess: (blob, record) => {
      const url = URL.createObjectURL(blob);
      const link = document.createElement("a");
      link.href = url;
      link.download = record.name;
      link.click();
      URL.revokeObjectURL(url);
    },
    onError: (error) => {
      reportError(
        error instanceof Error ? error.message : t("下载失败"),
        error,
      );
    },
  });

  const [publishRoot, setPublishRoot] = useState<string>();
  const canPublish =
    !!rootKey && !workspaceRoot && hasPermission("system:file:update");
  const canCreate = hasPermission("system:file:create") && Boolean(rootKey);
  const {
    inputRef: uploadInput,
    enqueueFiles,
    progress: uploadProgress,
  } = useFinderUpload(
    canCreate,
    async (file, update) => {
      if (!rootKey) {
        throw new Error(t("请先选择文件根目录"));
      }
      await uploadManagedFile(file, {
        publish: canPublish && publishRoot === rootKey,
        root_key: rootKey,
        path: currentPath || undefined,
        onUploadProgress: (percent) => update({ percent }),
      });
      return undefined;
    },
    refreshFiles,
  );

  const closePreview = () => {
    if (previewObjectUrl) {
      URL.revokeObjectURL(previewObjectUrl);
    }
    setPreviewing(null);
    setPreviewObjectUrl(undefined);
    setPreviewText(undefined);
    setPreviewError(undefined);
    setPreviewLoading(false);
  };

  const dismissContentEditor = () => {
    editorRequestId.current += 1;
    setContentEditing(null);
    setEditorContent("");
    setEditorOriginalContent("");
    setEditorUpdatedAt(undefined);
    setEditorLoading(false);
  };

  const closeContentEditor = () => {
    if (!editorDirty) {
      dismissContentEditor();
      return;
    }
    Modal.confirm({
      title: t("放弃未保存的修改？"),
      content: t("关闭编辑器后，本次修改将不会保留。"),
      okText: t("放弃修改"),
      okButtonProps: { danger: true },
      cancelText: t("继续编辑"),
      onOk: dismissContentEditor,
    });
  };

  const openContentEditor = async (record: ManagedFileRecord) => {
    if (!rootKey || !isEditableTextFile(record)) {
      return;
    }
    const requestId = editorRequestId.current + 1;
    editorRequestId.current = requestId;
    setContentEditing(record);
    setEditorContent("");
    setEditorOriginalContent("");
    setEditorUpdatedAt(record.updated_at ?? undefined);
    setEditorLoading(true);
    try {
      const data = await fetchManagedFileContent({
        root_key: rootKey,
        path: record.path,
      });
      if (editorRequestId.current !== requestId) {
        return;
      }
      setEditorContent(data.content);
      setEditorOriginalContent(data.content);
      setEditorUpdatedAt(data.updated_at ?? undefined);
    } catch (error) {
      if (editorRequestId.current !== requestId) {
        return;
      }
      setContentEditing(null);
      const reason =
        error instanceof Error ? error.message : t("文件内容加载失败");
      reportError(reason, error);
    } finally {
      if (editorRequestId.current === requestId) {
        setEditorLoading(false);
      }
    }
  };

  const saveContent = () => {
    if (!rootKey || !contentEditing) {
      reportError(t("请选择要编辑的文件"));
      return;
    }
    if (editorOverLimit) {
      reportError(t("文件超过 1 MiB，无法保存"));
      return;
    }
    updateContentMutation.mutate({
      rootKey,
      record: contentEditing,
      content: editorContent,
    });
  };

  const openPreview = async (record: ManagedFileRecord) => {
    if (!rootKey || record.is_dir) {
      return;
    }
    setPreviewing(record);
    setPreviewObjectUrl(undefined);
    setPreviewText(undefined);
    setPreviewError(undefined);
    setPreviewLoading(true);
    try {
      const blob = await previewManagedFile({
        root_key: rootKey,
        path: record.path,
      });
      if (isTextFile(record)) {
        setPreviewText(await decodeTextBlob(blob));
      } else {
        setPreviewObjectUrl(URL.createObjectURL(blob));
      }
    } catch (error) {
      const reason =
        error instanceof Error ? error.message : t("文件预览加载失败");
      setPreviewError(reason);
      reportError(reason, error);
    } finally {
      setPreviewLoading(false);
    }
  };

  const openRename = (record: ManagedFileRecord) => {
    setRenaming(record);
    renameForm.setFieldsValue({ name: record.name });
  };

  const openAccessEditor = (record: ManagedFileRecord) => {
    setAccessEditing(record);
    accessForm.setFieldsValue({
      visibility: record.visibility ?? "private",
      password_enabled: record.requires_password,
      password: undefined,
      clear_password: false,
    });
  };

  const copyUrl = async (record: ManagedFileRecord | FileRootRecord) => {
    const url =
      "path" in record
        ? record.visibility === "public" && record.public_url
          ? record.public_url
          : `/api/admin/files/download?root_key=${encodeURIComponent(rootKey ?? "")}&path=${encodeURIComponent(record.path)}`
        : record.url_path;
    await copyText(new URL(url, window.location.origin).toString());
  };

  const openPath = (path: string) => {
    setCurrentPath(path);
    setSelectedKey(null);
    setKeyword("");
  };

  const history = useFinderHistory(
    `${rootKey ?? ""}|${currentPath}`,
    (location) => {
      const separator = location.indexOf("|");
      setRootKey(location.slice(0, separator) || undefined);
      setCurrentPath(location.slice(separator + 1));
      setSelectedKey(null);
    },
  );

  const fileMenuItems = (record: ManagedFileRecord) => {
    const items: MenuProps["items"] = [
      record.is_dir
        ? {
            key: "open",
            icon: <FolderOpenOutlined />,
            label: t("打开"),
            onClick: () => openPath(record.path),
          }
        : isEditableTextFile(record) && hasPermission("system:file:update")
          ? {
              key: "edit",
              icon: <FileTextOutlined />,
              label: t("编辑文本"),
              onClick: () => openContentEditor(record),
            }
          : hasPermission("system:file:download")
            ? {
                key: "open-preview",
                icon: <EyeOutlined />,
                label: t("预览"),
                onClick: () => openPreview(record),
              }
            : null,
      { type: "divider" },
      !record.is_dir &&
      isEditableTextFile(record) &&
      hasPermission("system:file:download")
        ? {
            key: "preview",
            icon: <EyeOutlined />,
            label: t("预览"),
            onClick: () => openPreview(record),
          }
        : null,
      workspaceRoot
        ? null
        : {
            key: "copy-url",
            icon: <LinkOutlined />,
            label: t("复制 URL"),
            onClick: () => copyUrl(record),
          },
      !workspaceRoot &&
      rootKey &&
      record.requires_password &&
      record.public_url &&
      hasPermission("system:file:update")
        ? {
            key: "copy-direct",
            label: t("复制直达链接"),
            icon: <LinkOutlined />,
            onClick: () =>
              void copyDirectLink(record.public_url ?? "", {
                root_key: rootKey,
                path: record.path,
              }).catch(() => {}),
          }
        : null,
      !record.is_dir && hasPermission("system:file:download")
        ? {
            key: "download",
            icon: <CloudDownloadOutlined />,
            label: t("下载"),
            onClick: () => downloadMutation.mutate(record),
          }
        : null,
      !workspaceRoot && !record.is_dir && hasPermission("system:file:update")
        ? {
            key: "access",
            icon: <LinkOutlined />,
            label: t("访问设置"),
            onClick: () => openAccessEditor(record),
          }
        : null,
      hasPermission("system:file:update")
        ? {
            key: "rename",
            icon: <EditOutlined />,
            label: t("重命名"),
            onClick: () => openRename(record),
          }
        : null,
      hasPermission("system:file:delete") ? { type: "divider" } : null,
      hasPermission("system:file:delete")
        ? {
            key: "delete",
            icon: <DeleteOutlined />,
            label: t("删除"),
            danger: true,
            onClick: () =>
              Modal.confirm({
                title: record.is_dir
                  ? t("确认删除空文件夹？")
                  : t("确认删除文件？"),
                okText: t("删除"),
                okButtonProps: { danger: true },
                cancelText: t("取消"),
                onOk: () => deleteMutation.mutateAsync(record),
              }),
          }
        : null,
    ];
    return items;
  };

  const rows = useMemo(() => {
    const directories = browserQuery.data?.directories ?? [];
    const files = browserQuery.data?.files ?? [];
    const allRows = [...directories, ...files];
    if (!keyword) {
      return allRows;
    }
    const normalizedKeyword = keyword.toLowerCase();
    return allRows.filter(
      (row) =>
        row.name.toLowerCase().includes(normalizedKeyword) ||
        row.path.toLowerCase().includes(normalizedKeyword),
    );
  }, [browserQuery.data, keyword]);

  const currentPathSegments = pathSegments(currentPath);

  const renderPreviewContent = () => {
    if (previewLoading) {
      return (
        <div className="material-preview-empty">
          <Spin tip={t("正在加载预览")} />
        </div>
      );
    }
    if (!previewing) {
      return <Empty description={t("暂无预览内容")} />;
    }
    if (previewError) {
      return (
        <div className="material-preview-empty">
          <ExclamationCircleOutlined className="material-preview-large-icon" />
          <Typography.Text type="secondary">{previewError}</Typography.Text>
        </div>
      );
    }
    if (previewText !== undefined) {
      return <pre className="material-preview-text">{previewText}</pre>;
    }
    if (!previewObjectUrl) {
      return <Empty description={t("暂无预览内容")} />;
    }
    const kind = fileKind(previewing);
    if (kind === "image") {
      return (
        <img
          className="material-preview-image"
          src={previewObjectUrl}
          alt={previewing.name}
        />
      );
    }
    if (kind === "video") {
      return (
        <video
          className="material-preview-frame"
          src={previewObjectUrl}
          controls
        >
          <track kind="captions" />
        </video>
      );
    }
    if (kind === "audio") {
      return (
        <div className="material-preview-empty">
          <audio
            className="material-preview-audio"
            src={previewObjectUrl}
            controls
          >
            <track kind="captions" />
          </audio>
        </div>
      );
    }
    if (kind === "pdf") {
      return (
        <iframe
          className="material-preview-frame"
          src={previewObjectUrl}
          title={previewing.name}
        />
      );
    }
    return (
      <div className="material-preview-empty">
        <Typography.Text type="secondary">
          {t("该文件类型暂不支持在线预览，请下载后查看。")}
        </Typography.Text>
        <PermissionButton
          icon={<CloudDownloadOutlined />}
          permission="system:file:download"
          onClick={() => downloadMutation.mutate(previewing)}
        >
          {t("下载")}
        </PermissionButton>
      </div>
    );
  };

  const recordByPath = new Map(rows.map((row) => [row.path, row]));
  const finderItems: FinderItem[] = rows.map((row) => ({
    key: row.path,
    name: row.name,
    kind: finderKindOf({
      isFolder: row.is_dir,
      name: row.name,
      extension: row.extension,
      mimeType: row.mime_type,
    }),
    sizeBytes: row.is_dir ? null : row.size_bytes,
    modifiedAt: row.updated_at,
    badge:
      !row.is_dir && row.visibility === "public"
        ? {
            label: row.requires_password ? t("公开·需密码") : t("公开"),
            tone: row.requires_password ? "orange" : "green",
          }
        : undefined,
  }));
  const selectedRecord = selectedKey
    ? recordByPath.get(selectedKey)
    : undefined;
  const folderCount = rows.filter((row) => row.is_dir).length;
  const createMenuItems: MenuProps["items"] = [
    {
      key: "upload",
      icon: <CloudUploadOutlined />,
      label: t("上传文件"),
      disabled: !canCreate,
      onClick: () => uploadInput.current?.click(),
    },
    canPublish
      ? {
          key: "auto-publish",
          label: (
            <Space>
              {t("上传后默认公开链接")}
              <Switch size="small" checked={publishRoot === rootKey} />
            </Space>
          ),
          onClick: () =>
            setPublishRoot(publishRoot === rootKey ? undefined : rootKey),
        }
      : null,
    { type: "divider" },
    {
      key: "folder",
      icon: <FolderOutlined />,
      label: t("新建文件夹"),
      onClick: () => setFolderModalOpen(true),
    },
    {
      key: "file",
      icon: <FileAddOutlined />,
      label: t("新建文本文件"),
      onClick: () => {
        fileForm.setFieldsValue({ name: t("新建文件.txt"), content: "" });
        setFileModalOpen(true);
      },
    },
  ];

  const openItem = (key: string) => {
    const record = recordByPath.get(key);
    if (!record) return;
    if (record.is_dir) {
      openPath(record.path);
    } else if (
      isEditableTextFile(record) &&
      hasPermission("system:file:update")
    ) {
      openContentEditor(record);
    } else {
      openPreview(record);
    }
  };

  // Only open an attachment matched by the authenticated directory listing.
  // A folder refresh after saving must not reopen it.
  useEffect(() => {
    const path = requestedFile.current;
    if (!path || browserQuery.isFetching || !browserQuery.data) return;
    requestedFile.current = undefined;
    if (parentPath(path) !== currentPath) return;
    const record = recordByPath.get(path);
    if (!record || record.is_dir) {
      reportError(t("附件已移动或删除"));
      return;
    }
    setSelectedKey(path);
    openItem(path);
  });

  return (
    <div className="finder-page-shell">
      <FinderShell
        label={t("文件管理")}
        rootLabel={selectedRoot?.name ?? t("文件管理")}
        crumbs={currentPathSegments.map((segment) => ({
          key: segment.path,
          label: segment.name,
        }))}
        onCrumbClick={(key) => openPath(key ?? "")}
        nav={{
          canBack: history.canBack,
          canForward: history.canForward,
          canUp: Boolean(currentPath),
          onBack: history.back,
          onForward: history.forward,
          onUp: () => openPath(parentPathOf(currentPath) ?? ""),
        }}
        view={view}
        onViewChange={setView}
        search={{
          value: keyword,
          placeholder: t("搜索当前文件夹"),
          onChange: setKeyword,
        }}
        actions={
          <>
            {rootKey && canPublish && (
              <BatchPublish
                key={`${rootKey}:${currentPath}`}
                kind="files"
                root={rootKey}
                items={rows
                  .filter(
                    (item) =>
                      !item.is_dir &&
                      !item.requires_password &&
                      item.visibility !== "public",
                  )
                  .map((item) => ({ key: item.path, name: item.name }))}
                refresh={refreshFiles}
              />
            )}
            {canCreate ? (
              <Dropdown
                menu={{ items: createMenuItems }}
                trigger={["click"]}
                placement="bottomRight"
              >
                <Button
                  type="primary"
                  size="small"
                  icon={<PlusOutlined />}
                  aria-label={t("新建")}
                >
                  <span className="finder-action-label">{t("新建")}</span>
                </Button>
              </Dropdown>
            ) : null}
            <Tooltip title={t("刷新")}>
              <Button
                type="text"
                size="small"
                icon={<ReloadOutlined spin={browserQuery.isFetching} />}
                aria-label={t("刷新")}
                onClick={refreshFiles}
              />
            </Tooltip>
          </>
        }
        sidebar={
          <>
            <FinderSidebarSection title={t("位置")}>
              {roots.length === 0 && !rootsQuery.isLoading ? (
                <Typography.Text
                  type="secondary"
                  className="finder-sidebar-hint"
                >
                  {t("请在存储配置中添加文件管理根目录")}
                </Typography.Text>
              ) : null}
              {roots.map((root) => (
                <FinderSidebarItem
                  key={root.key}
                  icon={<HddOutlined />}
                  label={root.name}
                  hint={`${root.url_path}\n${root.local_root}`}
                  active={root.key === rootKey}
                  onClick={() => {
                    setRootKey(root.key);
                    setCurrentPath("");
                  }}
                />
              ))}
            </FinderSidebarSection>
            {selectedRoot ? (
              <FinderSidebarSection title={t("文件夹")}>
                <FinderTree
                  selectedKeys={[currentPath]}
                  expandedKeys={expandedTreeKeys}
                  treeData={treeData}
                  loadData={(node) => loadTreeChildren(String(node.key))}
                  onExpand={(keys) => setExpandedTreeKeys(keys)}
                  onSelect={(keys) => openPath(String(keys[0] ?? ""))}
                />
              </FinderSidebarSection>
            ) : null}
          </>
        }
        status={
          selectedRecord
            ? t("已选择“{0}”，共 {1} 项", selectedRecord.name, rows.length)
            : t(
                "{0} 个文件夹，{1} 个文件",
                folderCount,
                rows.length - folderCount,
              )
        }
        statusAside={
          selectedRoot && !workspaceRoot ? (
            <Typography.Text
              type="secondary"
              copyable={{
                text: new URL(
                  selectedRoot.url_path,
                  window.location.origin,
                ).toString(),
                tooltips: [t("复制根 URL"), t("已复制")],
              }}
            >
              {selectedRoot.url_path}
            </Typography.Text>
          ) : null
        }
        overlay={
          uploadProgress ? (
            <FinderProgress
              name={uploadProgress.name}
              percent={uploadProgress.percent}
              batch={uploadProgress}
            />
          ) : null
        }
      >
        <FinderUploadArea
          enabled={canCreate}
          inputRef={uploadInput}
          onFiles={enqueueFiles}
        >
          <FinderItems
            backgroundMenu={[
              ...(canCreate ? createMenuItems : []),
              {
                key: "refresh",
                label: t("刷新"),
                icon: <ReloadOutlined />,
                onClick: refreshFiles,
              },
            ]}
            items={finderItems}
            view={view}
            loading={browserQuery.isFetching}
            selectedKey={selectedKey}
            onSelect={setSelectedKey}
            onOpen={openItem}
            menuItems={(key) => {
              const record = recordByPath.get(key);
              return record ? fileMenuItems(record) : [];
            }}
            empty={
              <Empty
                image={Empty.PRESENTED_IMAGE_SIMPLE}
                description={
                  !rootKey
                    ? t("请选择左侧的位置")
                    : keyword
                      ? t("没有匹配的文件")
                      : canCreate
                        ? t("空文件夹，可拖拽文件到这里上传")
                        : t("空文件夹")
                }
              />
            }
          />
        </FinderUploadArea>
      </FinderShell>
      <Modal
        title={t("新建文件")}
        open={fileModalOpen}
        onCancel={() => {
          setFileModalOpen(false);
          fileForm.resetFields();
        }}
        onOk={() => fileForm.submit()}
        confirmLoading={createFileMutation.isPending}
      >
        <Form
          form={fileForm}
          layout="vertical"
          onFinish={(values) => createFileMutation.mutate(values)}
        >
          <Form.Item label={t("当前目录")}>
            <Typography.Text>{currentPath || t("根目录")}</Typography.Text>
          </Form.Item>
          <Form.Item
            name="name"
            label={t("文件名称")}
            rules={[
              { required: true, message: t("请输入文件名称") },
              {
                pattern: /^[^/\\]+$/,
                message: t("文件名称不能包含 / 或 \\"),
              },
            ]}
          >
            <Input placeholder={t("例如 notes.txt")} autoFocus />
          </Form.Item>
          <Form.Item name="content" label={t("初始内容（可选）")}>
            <Input.TextArea
              rows={8}
              placeholder={t("可留空，创建后可以继续编辑")}
              spellCheck={false}
            />
          </Form.Item>
        </Form>
      </Modal>
      <Modal
        title={t("新建文件夹")}
        open={folderModalOpen}
        onCancel={() => setFolderModalOpen(false)}
        onOk={() => folderForm.submit()}
        confirmLoading={createFolderMutation.isPending}
      >
        <Form
          form={folderForm}
          layout="vertical"
          onFinish={(values) => createFolderMutation.mutate(values)}
        >
          <Form.Item label={t("当前目录")}>
            <Typography.Text>{currentPath || t("根目录")}</Typography.Text>
          </Form.Item>
          <Form.Item
            name="name"
            label={t("文件夹名称")}
            rules={[{ required: true, message: t("请输入文件夹名称") }]}
          >
            <Input placeholder={t("例如 images")} />
          </Form.Item>
        </Form>
      </Modal>
      <Modal
        title={t("重命名")}
        open={Boolean(renaming)}
        onCancel={() => setRenaming(null)}
        onOk={() => renameForm.submit()}
        confirmLoading={renameMutation.isPending}
      >
        <Form
          form={renameForm}
          layout="vertical"
          onFinish={(values) => renameMutation.mutate(values)}
        >
          <Form.Item label={t("当前路径")}>
            <Typography.Text>{renaming?.path ?? "-"}</Typography.Text>
          </Form.Item>
          <Form.Item
            name="name"
            label={t("新名称")}
            rules={[{ required: true, message: t("请输入新名称") }]}
          >
            <Input />
          </Form.Item>
        </Form>
      </Modal>
      <Modal
        title={t("访问设置")}
        open={Boolean(accessEditing)}
        onCancel={() => setAccessEditing(null)}
        onOk={() => accessForm.submit()}
        confirmLoading={accessMutation.isPending}
      >
        <Form
          form={accessForm}
          layout="vertical"
          initialValues={{ visibility: "private", password_enabled: false }}
          onFinish={(values) => accessMutation.mutate(values)}
        >
          <Form.Item label={t("文件路径")}>
            <Typography.Text>{accessEditing?.path ?? "-"}</Typography.Text>
          </Form.Item>
          <Form.Item name="visibility" label={t("访问方式")}>
            <Segmented
              options={[
                { label: t("私有"), value: "private" },
                { label: t("公开"), value: "public" },
              ]}
            />
          </Form.Item>
          {accessVisibility === "public" ? (
            <Form.Item
              name="password_enabled"
              label={t("访问密码")}
              valuePropName="checked"
            >
              <Switch
                checkedChildren={t("启用")}
                unCheckedChildren={t("关闭")}
              />
            </Form.Item>
          ) : null}
          {accessVisibility === "public" && accessPasswordEnabled ? (
            <Form.Item
              name="password"
              label={
                accessEditing?.requires_password
                  ? t("新访问密码")
                  : t("访问密码")
              }
              rules={[
                {
                  required: !accessEditing?.requires_password,
                  message: t("请输入访问密码"),
                },
              ]}
            >
              <Input.Password placeholder={t("留空则保留原密码")} />
            </Form.Item>
          ) : null}
          {accessEditing?.requires_password ? (
            <Form.Item name="clear_password" valuePropName="checked">
              <Switch
                checkedChildren={t("清除原密码")}
                unCheckedChildren={t("保留原密码")}
              />
            </Form.Item>
          ) : null}
          {accessEditing?.public_url ? (
            <Form.Item label={t("公开链接")}>
              {rootKey && accessEditing.requires_password && (
                <DirectLink
                  link={accessEditing.public_url}
                  resource={{ root_key: rootKey, path: accessEditing.path }}
                />
              )}
              <Typography.Text copyable>
                {new URL(
                  accessEditing.public_url,
                  window.location.origin,
                ).toString()}
              </Typography.Text>
            </Form.Item>
          ) : null}
        </Form>
      </Modal>
      <Modal
        title={
          contentEditing
            ? t("编辑文本：{0}", contentEditing.name)
            : t("编辑文本")
        }
        open={Boolean(contentEditing)}
        onCancel={closeContentEditor}
        maskClosable={false}
        width="min(1120px, 96vw)"
        className="managed-file-editor-modal"
        footer={
          <div className="managed-file-editor-footer">
            <Typography.Text
              type={editorOverLimit ? "danger" : "secondary"}
              className="managed-file-editor-size"
            >
              {formatBytes(editorByteSize)} / 1 MiB
            </Typography.Text>
            <Space>
              <Button onClick={closeContentEditor}>{t("关闭")}</Button>
              <Button
                type="primary"
                icon={<SaveOutlined />}
                loading={updateContentMutation.isPending}
                disabled={
                  editorLoading ||
                  !editorDirty ||
                  editorOverLimit ||
                  updateContentMutation.isPending
                }
                onClick={saveContent}
              >
                {t("保存")}
              </Button>
            </Space>
          </div>
        }
      >
        <Spin spinning={editorLoading} tip={t("正在读取文件")}>
          <div className="managed-file-editor-shell">
            <div className="managed-file-editor-meta">
              <Space wrap size={6}>
                <Tag>UTF-8</Tag>
                <Typography.Text type="secondary" ellipsis>
                  {contentEditing?.path ?? "-"}
                </Typography.Text>
              </Space>
              <Typography.Text type="secondary">
                {editorUpdatedAt
                  ? t(
                      "更新于 {0}",
                      new Date(editorUpdatedAt).toLocaleString("zh-CN"),
                    )
                  : t("尚无更新时间")}
              </Typography.Text>
            </div>
            {!editorLoading && contentEditing && (
              <Suspense fallback={<Spin />}>
                <FileEditor
                  key={contentEditing.path}
                  filename={contentEditing.name}
                  value={editorContent}
                  onChange={setEditorContent}
                  onSave={() => {
                    if (
                      editorDirty &&
                      !editorOverLimit &&
                      !updateContentMutation.isPending
                    )
                      saveContent();
                  }}
                />
              </Suspense>
            )}
            {editorOverLimit ? (
              <Typography.Text type="danger">
                {t("当前内容超过 1 MiB，请缩减后再保存。")}
              </Typography.Text>
            ) : null}
          </div>
        </Spin>
      </Modal>
      <Modal
        title={previewing ? t("预览：{0}", previewing.name) : t("文件预览")}
        open={Boolean(previewing)}
        onCancel={closePreview}
        footer={
          previewing ? (
            <Space wrap className="material-preview-actions">
              {!workspaceRoot && (
                <Button
                  icon={<LinkOutlined />}
                  onClick={() => copyUrl(previewing)}
                >
                  {t("复制URL")}
                </Button>
              )}
              <PermissionButton
                icon={<CloudDownloadOutlined />}
                permission="system:file:download"
                loading={downloadMutation.isPending}
                onClick={() => downloadMutation.mutate(previewing)}
              >
                {t("下载")}
              </PermissionButton>
              {isEditableTextFile(previewing) ? (
                <PermissionButton
                  icon={<FileTextOutlined />}
                  permission="system:file:update"
                  onClick={() => {
                    const record = previewing;
                    closePreview();
                    openContentEditor(record);
                  }}
                >
                  {t("编辑文本")}
                </PermissionButton>
              ) : null}
              <Button onClick={closePreview}>{t("关闭")}</Button>
            </Space>
          ) : null
        }
        width="min(960px, 96vw)"
        className="material-preview-modal"
      >
        <div className="material-preview-body">{renderPreviewContent()}</div>
      </Modal>
    </div>
  );
}

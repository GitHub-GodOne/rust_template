import { useState } from "react";

export function useServerPagination(initialSize = 10) {
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(initialSize);
  function onChange(next: number, size: number) {
    setPage(size === pageSize ? next : 1);
    setPageSize(size);
  }
  return { page, setPage, pageSize, onChange };
}

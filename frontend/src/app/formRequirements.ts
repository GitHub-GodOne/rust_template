export type CatalogPage = {
  key: string;
  transaction_code?: string;
  native?: boolean;
  fields?: { key: string; edit: boolean; required?: boolean }[];
  actions?: {
    operation: string;
    method: string;
    path: string;
    fields?: string[];
  }[];
};

export type FormOperation = "Create" | "Update";

/** Only bind the editable fields of the action that serves this web form. */
export function requiredKeys(
  page: CatalogPage | undefined,
  operation: FormOperation,
) {
  if (!page || page.native) return [];
  const base = `admin/${page.key}`;
  const path = operation === "Create" ? base : `${base}/{id}`;
  const method = operation === "Create" ? "Post" : "Put";
  const action = page.actions?.find(
    (a) => a.operation === operation && a.path === path && a.method === method,
  );
  if (!action) return [];
  return (page.fields ?? [])
    .filter(
      (f) =>
        f.edit &&
        f.required &&
        (!action.fields?.length || action.fields.includes(f.key)),
    )
    .map((f) => f.key);
}

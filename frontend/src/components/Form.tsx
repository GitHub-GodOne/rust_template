import {
  Form as AntForm,
  type FormItemProps,
  type FormProps,
  Input,
} from "antd";
import { createContext, isValidElement, useContext, useMemo } from "react";
import { type FormOperation, requiredKeys } from "../app/formRequirements";
import { useAuthStore } from "../stores/auth";
import { reportFormValidation } from "../utils/diagnostics";

const RequiredFields = createContext<readonly string[]>([]);

type BusinessFormProps<Values> = FormProps<Values> & {
  children?: React.ReactNode;
  catalogPage?: string;
  operation?: FormOperation;
};

function BusinessForm<Values>({
  catalogPage,
  operation,
  ...props
}: BusinessFormProps<Values>) {
  const page = useAuthStore((state) =>
    catalogPage ? state.catalogPages[catalogPage] : undefined,
  );
  const required = useMemo(
    () => (operation ? requiredKeys(page, operation) : []),
    [page, operation],
  );
  return (
    <RequiredFields.Provider value={required}>
      <AntForm<Values>
        {...props}
        onFinishFailed={(info) => {
          reportFormValidation(info);
          props.onFinishFailed?.(info);
        }}
      />
    </RequiredFields.Provider>
  );
}

function Field(props: FormItemProps) {
  const required = useContext(RequiredFields);
  const child = props.children;
  const plainText =
    isValidElement(child) &&
    (child.type === Input || child.type === Input.TextArea);
  const isConfigured =
    typeof props.name === "string" &&
    required.includes(props.name) &&
    !props.hidden &&
    !(
      isValidElement<{ disabled?: boolean; readOnly?: boolean }>(child) &&
      (child.props.disabled || child.props.readOnly)
    );
  const hasRequired = props.rules?.some(
    (rule) => typeof rule === "object" && rule.required && !rule.warningOnly,
  );
  const baseRules =
    isConfigured && !hasRequired
      ? [...(props.rules ?? []), { required: true }]
      : props.rules;
  const rules = plainText
    ? baseRules?.map((rule) =>
        typeof rule === "object" &&
        rule.required &&
        !("validator" in rule) &&
        (!rule.type || rule.type === "string")
          ? { ...rule, whitespace: true }
          : rule,
      )
    : baseRules;
  return <AntForm.Item {...props} rules={rules} />;
}

export const Form = Object.assign(BusinessForm, {
  Item: Field,
  List: AntForm.List,
  useForm: AntForm.useForm,
  useWatch: AntForm.useWatch,
  useFormInstance: AntForm.useFormInstance,
  Provider: AntForm.Provider,
  ErrorList: AntForm.ErrorList,
});

/** Preserve the rejection so a failed validation cannot fall through to the request. */
export function rejectInvalidForm(error: unknown): never {
  reportFormValidation(error);
  throw error;
}

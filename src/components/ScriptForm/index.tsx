import { Form, FormInstance, Input } from "antd";
import { Rule } from "antd/es/form";
import { FormValues, FormWidget } from "../../model/scripting/formWidgets";
import styles from './styles.module.css';

export interface ScriptFormProps {
    /** Widgets as defined by a script */
    widgets: FormWidget[],
    /** Lets the parent trigger submission, e.g. from a modal's OK button */
    form: FormInstance<FormValues>,
    onSubmit: (values: FormValues) => void,
    disabled?: boolean,
}

/**
 * Renders script-defined form widgets. Not tied to any particular scripting feature.
 */
export default function ScriptForm({ widgets, form, onSubmit, disabled }: ScriptFormProps) {
    const initialValues = Object.fromEntries(
        widgets
            .filter(widget => widget.default !== null)
            .map(widget => [widget.key, widget.default])
    );

    function handleFinish(values: Record<string, string | undefined>) {
        // Untouched optional fields come back as undefined; the backend treats absent keys as empty
        const entered = Object.entries(values)
            .filter((entry): entry is [string, string] => entry[1] !== undefined);

        onSubmit(Object.fromEntries(entered));
    }

    return (
        <Form form={form} layout="vertical" initialValues={initialValues} onFinish={handleFinish} disabled={disabled}>
            {
                widgets.map(widget => (
                    <Form.Item key={widget.key} name={widget.key} label={widget.label} rules={rulesFor(widget)}>
                        {renderWidget(widget)}
                    </Form.Item>
                ))
            }
        </Form>
    );
}

function rulesFor(widget: FormWidget): Rule[] {
    return widget.required
        ? [{ required: true, whitespace: true, message: `${widget.label} is required` }]
        : [];
}

function renderWidget(widget: FormWidget) {
    switch (widget.type) {
        case 'textInput':
            return <Input placeholder={widget.placeholder ?? undefined} />;
        case 'textArea':
            return (
                <Input.TextArea
                    className={styles.monospace}
                    rows={widget.rows}
                    placeholder={widget.placeholder ?? undefined}
                    spellCheck={false}
                />
            );
    }
}

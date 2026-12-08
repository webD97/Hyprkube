/**
 * Generic form widgets that scripts use to ask the user for input.
 * Mirrors `scripting::types::form_widgets` in the backend.
 */

type WidgetBase = {
    key: string,
    label: string,
    placeholder: string | null,
    default: string | null,
    required: boolean,
};

export type TextInputWidget = WidgetBase & { type: 'textInput' };
export type TextAreaWidget = WidgetBase & { type: 'textArea', rows: number };

export type FormWidget = TextInputWidget | TextAreaWidget;

/** Entered values, keyed by `FormWidget.key` */
export type FormValues = Record<string, string>;

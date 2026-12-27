{% include "ts_models/imports.ts" %}
export interface {{ class }}{% if problem %} extends HttpProblem{% endif %} {
{% if fields.is_empty() && !problem %}  // (no fields)
{% endif -%}
{% for field in fields %}  {{ field.name }}{% if field.optional %}?{% endif %}: {{ field.ty }};
{% endfor %}}

{% include "ts_models/codecs.ts" %}

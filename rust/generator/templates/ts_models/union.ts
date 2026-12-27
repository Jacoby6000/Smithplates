{% include "ts_models/imports.ts" %}
{% for variant in variants -%}
export interface {{ variant.class }} {
  {{ variant.name }}: {{ variant.ty }};
}

{% endfor -%}
export type {{ class }} = {% for variant in variants %}{% if !loop.first %} | {% endif %}{{ variant.class }}{% endfor %};

{% include "ts_models/codecs.ts" %}

{% include "ts_models/index.ts" %}

export enum {{ class }} {
{% for (name, value) in values %}  {{ name }} = {{ value }},
{% endfor %}}

export function parse{{ class }}(value: unknown): {{ class }} {
  return value as {{ class }};
}

export function serialize{{ class }}(value: {{ class }}): {{ class }} {
  return value;
}

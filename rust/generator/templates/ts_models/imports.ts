{% include "ts_models/index.ts" %}
{% for item in imports -%}
import { {{ item.name }}{% if item.alias != item.name %} as {{ item.alias }}{% endif %} } from "{{ item.path }}";
{% endfor -%}

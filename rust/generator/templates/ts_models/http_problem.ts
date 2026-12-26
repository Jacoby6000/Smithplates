{% include "index.ts" %}

/** RFC 9457 problem details object (`application/problem+json`). */
export interface {{ class }} {
  type?: string | null;
  title?: string | null;
  status?: number | null;
  detail?: string | null;
  instance?: string | null;
}

{% include "codecs.ts" %}

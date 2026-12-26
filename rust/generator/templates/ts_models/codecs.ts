export function parse{{ class }}(value: unknown): {{ class }} {
  return value as {{ class }};
}

export function serialize{{ class }}(value: {{ class }}): Record<string, unknown> {
  return { ...value };
}

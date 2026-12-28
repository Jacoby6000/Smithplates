def _map_json_epoch_seconds(value: object) -> float:
    from datetime import datetime, timezone

    if isinstance(value, (int, float)):
        return float(value)
    instant = datetime.fromisoformat(str(value))
    if instant.tzinfo is None:
        instant = instant.replace(tzinfo=timezone.utc)
    return instant.timestamp()

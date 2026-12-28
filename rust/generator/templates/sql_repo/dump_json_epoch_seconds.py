def _json_dump_epoch_seconds(value: float | datetime) -> str:
    from datetime import datetime, timezone

    if isinstance(value, datetime):
        if value.tzinfo is None:
            return value.replace(tzinfo=timezone.utc).isoformat()
        return value.astimezone(timezone.utc).isoformat()
    return datetime.fromtimestamp(value, timezone.utc).isoformat()

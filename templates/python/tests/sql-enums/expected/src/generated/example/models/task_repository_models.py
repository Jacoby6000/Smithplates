# Generated from example#TaskRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass

from generated.example.task_priority import TaskPriority
from generated.example.task_status import TaskStatus


@dataclass
class Task:
    id: uuid.UUID
    label: str | None
    status: TaskStatus | None
    priority: TaskPriority | None

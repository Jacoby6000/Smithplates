# Generated from example#RecordRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass


@dataclass
class ChoiceBranch:
    branch: Branch


@dataclass
class ChoiceText:
    text: str


Choice = ChoiceBranch | ChoiceText


@dataclass
class SingletonChoiceLeaf:
    leaf: Leaf


SingletonChoice = SingletonChoiceLeaf


@dataclass
class Record:
    id: uuid.UUID
    leaves: dict[str, Leaf]
    choices: list[Choice]
    singleton_choices: list[SingletonChoice]
    groups: dict[str, list[Branch]] | None


@dataclass
class Branch:
    count: int


@dataclass
class Leaf:
    text: str

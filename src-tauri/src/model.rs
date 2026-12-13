// SPDX-License-Identifier: MPL-2.0

use serde::{Deserialize, Serialize};

#[derive(Debug, Copy, Clone, Serialize, PartialEq, Eq)]
pub struct Day {
    pub start: i64,
    pub end: i64,
    pub now: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct JournalDay {
    pub day: Day,
    pub entries: Vec<Entry>,
    pub seconds: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: i64,
    pub name: String,
    pub seconds: i64,
    pub color: u16,
    pub archived: bool,
    pub entry_count: i64,
    pub total_seconds: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExpectedDay {
    pub date: String,
    pub removed: i64,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct RemovalDay {
    pub date: String,
    pub before: i64,
    pub removed: i64,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemovalPreview {
    pub task_id: i64,
    pub count: i64,
    pub seconds: i64,
    pub days: Vec<RemovalDay>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: i64,
    pub task_id: i64,
    pub start: i64,
    pub end: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Recovery {
    pub entry_id: i64,
    pub task_id: i64,
    pub start: i64,
    pub confirmed: i64,
    pub returned: i64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub day: Day,
    pub next_task_id: i64,
    pub tasks: Vec<Task>,
    pub entries: Vec<Entry>,
    pub undo_id: Option<i64>,
    pub recovery: Option<Recovery>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Action {
    Add {
        name: String,
        start: bool,
        color: u16,
    },
    UpdateTask {
        task_id: i64,
        name: String,
        color: u16,
    },
    ArchiveTask {
        task_id: i64,
        entry_id: Option<i64>,
    },
    RestoreTask {
        task_id: i64,
    },
    DeleteTask {
        task_id: i64,
        expected_count: i64,
        expected_seconds: i64,
        confirm_entries: bool,
        expected_days: Vec<ExpectedDay>,
    },
    Start {
        task_id: i64,
    },
    Pause {
        entry_id: i64,
    },
    Edit {
        entry_id: i64,
        expected_end: i64,
        end: i64,
    },
    ResolveRecovery {
        entry_id: i64,
        end: i64,
    },
    Undo {
        edit_id: i64,
    },
}

use std::collections::HashSet;
#[cfg(feature = "sqlite")]
use std::path::Path;

use nu_engine::command_prelude::*;
use nu_protocol::{HistoryFileFormat, shell_error::generic::GenericError};
use reedline::FileBackedHistory;
#[cfg(feature = "sqlite")]
use reedline::ReedlineError;

use super::fields;

#[derive(Clone)]
pub struct HistoryDelete;

impl Command for HistoryDelete {
    fn name(&self) -> &str {
        "history delete"
    }

    fn description(&self) -> &str {
        "Delete commands from the history."
    }

    fn extra_description(&self) -> &str {
        "The input is either command lines or rows of `history`. All entries with the same command line are deleted, no matter when and in which session they ran.

The command that is running stays in the history. To keep it out as well, start the line with a space."
    }

    fn signature(&self) -> Signature {
        Signature::build("history delete")
            .category(Category::History)
            .input_output_types(vec![
                (Type::String, Type::Nothing),
                (Type::List(Box::new(Type::String)), Type::Nothing),
                (Type::record(), Type::Nothing),
                (Type::table(), Type::Nothing),
            ])
            .allow_variants_without_examples(true)
    }

    fn search_terms(&self) -> Vec<&str> {
        vec!["remove", "forget", "password", "secret"]
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "history | where command =~ hunter2 | history delete",
                description: "Delete every command that contains a password",
                result: None,
            },
            Example {
                example: "history | last | history delete",
                description: "Delete the last command",
                result: None,
            },
            Example {
                example: "'rm -rf build' | history delete",
                description: "Delete a command by its exact text",
                result: None,
            },
        ]
    }

    fn run(
        &self,
        engine_state: &EngineState,
        _stack: &mut Stack,
        call: &Call,
        input: PipelineData,
    ) -> Result<PipelineData, ShellError> {
        let head = call.head;
        let input = match input.into_value(head)? {
            // `history` returns a query that has not run yet.
            Value::Custom { val, .. } => val.to_base_value(head)?,
            value => value,
        };
        let commands = match input {
            Value::List { vals, .. } => vals
                .into_iter()
                .map(|value| command_line(value, head))
                .collect(),
            value => command_line(value, head).map(|command| HashSet::from([command])),
        }?;

        let Some(history) = engine_state.history_config() else {
            return Ok(PipelineData::empty());
        };
        let Some(path) = history.file_path(&engine_state.config_dirs.history_dir) else {
            return Err(ShellError::ConfigDirNotFound { span: head });
        };
        if commands.is_empty() || !path.exists() {
            return Ok(PipelineData::empty());
        }

        match history.file_format {
            HistoryFileFormat::Plaintext => {
                FileBackedHistory::with_file(history.max_size as usize, path)
                    .and_then(|mut history| history.delete_command_lines(&commands))
            }
            #[cfg(not(feature = "sqlite"))]
            HistoryFileFormat::Sqlite => {
                return Err(ShellError::Generic(
                    GenericError::new(
                        "Could not delete from the history",
                        "SQLite is not supported",
                        head,
                    )
                    .with_help("Compile Nushell with `sqlite` feature"),
                ));
            }
            #[cfg(feature = "sqlite")]
            HistoryFileFormat::Sqlite => {
                delete_from_sqlite(&path, commands, engine_state.current_history_item_id)
            }
        }
        .map_err(|err| {
            ShellError::Generic(GenericError::new(
                "Could not delete from the history",
                err.to_string(),
                head,
            ))
        })?;
        Ok(PipelineData::empty())
    }
}

#[cfg(feature = "sqlite")]
fn delete_from_sqlite(
    path: &Path,
    commands: HashSet<String>,
    running: Option<i64>,
) -> Result<(), ReedlineError> {
    use reedline::{
        CommandLineSearch, History, SearchDirection, SearchFilter, SearchQuery, SqliteBackedHistory,
    };

    let mut history = SqliteBackedHistory::with_file(path.to_path_buf(), None, None)?;
    for command in commands {
        let entries = history.search(SearchQuery {
            filter: SearchFilter::from_text_search(CommandLineSearch::Exact(command), None),
            ..SearchQuery::everything(SearchDirection::Forward, None)
        })?;
        for id in entries.into_iter().filter_map(|entry| entry.id) {
            // The REPL still adds the duration and the exit code to this one.
            if Some(id.0) != running {
                history.delete(id)?;
            }
        }
    }
    Ok(())
}

fn command_line(value: Value, head: Span) -> Result<String, ShellError> {
    match value {
        Value::Record { .. } => value
            .get_data_by_key(fields::COMMAND_LINE)
            .ok_or_else(|| ShellError::CantFindColumn {
                col_name: fields::COMMAND_LINE.into(),
                span: head,
                src_span: value.span(),
            })?
            .into_string(),
        value => value.into_string(),
    }
}

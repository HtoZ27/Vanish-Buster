//! The history commands of the CLI, kept apart from the long argument parser.

use crate::json;
use crate::pkg::GlobalOpts;
use crate::ui;

/// Show the last operations.
pub fn history(opts: &GlobalOpts) -> Result<i32, String> {
    let entries = crate::history::entries(200)
        .map_err(|error| format!("the history could not be read: {error}"))?;
    if entries.is_empty() {
        if opts.json {
            println!("[]");
            return Ok(0);
        }
        ui::info(ui::tr("The history is empty.", "السجل فارغ."));
        return Ok(0);
    }

    if opts.json {
        let items: Vec<String> = entries
            .iter()
            .map(|entry| {
                format!(
                    "{{\"time\":{},\"action\":{},\"backend\":{},\"packages\":{},\"result\":{},\"detail\":{}}}",
                    json::string(&entry.time),
                    json::string(&entry.action),
                    json::string(&entry.backend),
                    json::string_array(&entry.packages),
                    json::string(&entry.result),
                    json::string(&entry.detail),
                )
            })
            .collect();
        println!("[{}]", items.join(","));
        return Ok(0);
    }

    for entry in &entries {
        let mark = if entry.result == "ok" {
            ui::green("\u{2714}")
        } else {
            ui::red("\u{2716}")
        };
        println!(
            "{mark} {}  {}  [{}]  {}",
            entry.time,
            entry.action,
            entry.backend,
            entry.packages.join(", ")
        );
        if !entry.detail.is_empty() {
            println!("   {}", entry.detail);
        }
    }
    Ok(0)
}

/// Empty the log.
pub fn clear(opts: &GlobalOpts) -> Result<i32, String> {
    crate::history::clear()
        .map_err(|error| format!("the history could not be cleared: {error}"))?;
    if opts.json {
        println!("{{\"cleared\":true}}");
        return Ok(0);
    }
    ui::ok(ui::tr("The history was cleared.", "تم مسح السجل."));
    Ok(0)
}

/// Undo the last cleanup by bringing its folders back from the trash.
pub fn restore(opts: &GlobalOpts) -> Result<i32, String> {
    match crate::trash::restore_last() {
        Ok(0) => {
            if opts.json {
                println!("{{\"restored\":0}}");
            } else {
                ui::info(ui::tr(
                    "There is no cleanup to restore.",
                    "لا يوجد تنظيف لاستعادته.",
                ));
            }
            Ok(0)
        }
        Ok(count) => {
            if opts.json {
                println!("{{\"restored\":{count}}}");
            } else {
                let en = format!("Restored {count} folders.");
                let ar = format!("استُعيدت {count} مجلدًا.");
                ui::ok(ui::tr(&en, &ar));
            }
            Ok(0)
        }
        Err(error) => Err(error),
    }
}

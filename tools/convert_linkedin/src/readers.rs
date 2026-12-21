//! Reading CSV / XLSX export files and classifying their columns by keyword.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use calamine::Data;
use csv::StringRecord;

/// A parsed tabular file: header row + data rows (all cells as strings).
pub struct Table {
    pub header: StringRecord,
    pub rows: Vec<StringRecord>,
}

/// Column roles and the keywords used to detect them (case-insensitive;
/// the first matching column wins, so the detection is position-independent).
const ROLE_KEYWORDS: &[(&str, &[&str])] = &[
    (
        // "followed" / "connected" / "joined" cover "Followed On",
        // "Connected On"…
        "date",
        &[
            "date",
            "time",
            "published",
            "timestamp",
            "created",
            "started",
            "followed",
            "joined",
            "connected",
        ],
    ),
    ("impressions", &["impression"]),
    ("reactions", &["reaction", "react", "like"]),
    ("comments", &["comment"]),
    ("clicks", &["click"]),
    // Deliberately specific: a generic "views" would capture video views, not
    // profile views. We only keep the "profile view" column.
    ("views", &["profile view"]),
];

/// Returns `{role: column_index}` for a CSV/XLSX header.
pub fn classify_headers(header: &StringRecord) -> HashMap<&'static str, usize> {
    let mut roles = HashMap::new();
    let lowered: Vec<String> = header.iter().map(|h| h.trim().to_lowercase()).collect();
    for (role, keywords) in ROLE_KEYWORDS {
        for (idx, name) in lowered.iter().enumerate() {
            if roles.contains_key(*role) {
                break;
            }
            if keywords.iter().any(|kw| name.contains(kw)) {
                roles.insert(*role, idx);
            }
        }
    }
    roles
}

/// Reads a CSV file, sniffing the delimiter (";" vs ",") like LinkedIn exports
/// require. Handles a UTF-8 BOM.
///
/// Files that cannot be decoded are skipped with a warning (`None`) instead of
/// aborting the whole conversion.
pub fn read_csv_rows(path: &Path) -> Option<Table> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) => {
            eprintln!("  [skipped] {}: cannot read ({e})", path.display());
            return None;
        }
    };
    let bytes = strip_bom(bytes);
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(e) => {
            eprintln!(
                "  [warning] {}: not valid UTF-8, decoding lossily ({e})",
                path.display()
            );
            String::from_utf8_lossy(e.as_bytes()).into_owned()
        }
    };

    // Delimiter sniffing over the first 4096 characters, as before the port.
    let sample: String = text.chars().take(4096).collect();
    let delimiter = if sample.contains(';') && !sample.contains(',') {
        b';'
    } else {
        b','
    };

    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes());

    let mut records: Vec<StringRecord> = Vec::new();
    for record in reader.records() {
        match record {
            Ok(record) => records.push(record),
            Err(e) => {
                eprintln!("  [warning] {}: CSV parse error ({e})", path.display());
                break;
            }
        }
    }
    if records.is_empty() {
        return None;
    }
    let header = records.remove(0);
    Some(Table {
        header,
        rows: records,
    })
}

/// Reads the first worksheet of an XLSX file (via `calamine`). Returns `None`
/// with a warning when the file cannot be read.
pub fn read_xlsx_rows(path: &Path) -> Option<Table> {
    use calamine::Reader;

    let mut workbook = match calamine::open_workbook_auto(path) {
        Ok(workbook) => workbook,
        Err(e) => {
            eprintln!("  [skipped] {}: cannot open XLSX ({e})", path.display());
            return None;
        }
    };
    let range = match workbook.worksheet_range_at(0) {
        Some(Ok(range)) => range,
        Some(Err(e)) => {
            eprintln!("  [skipped] {}: XLSX read error ({e})", path.display());
            return None;
        }
        None => {
            eprintln!("  [skipped] {}: no worksheet found", path.display());
            return None;
        }
    };

    let rows: Vec<Vec<String>> = range
        .rows()
        .map(|row| row.iter().map(cell_to_string).collect())
        .collect();
    let mut rows = rows.into_iter();
    let header: Vec<String> = rows.next()?;
    Some(Table {
        header: StringRecord::from(header),
        rows: rows.map(StringRecord::from).collect(),
    })
}

/// Converts a spreadsheet cell into the string a CSV cell would have contained.
fn cell_to_string(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.clone(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => f.to_string(),
        Data::Bool(b) => {
            if *b {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        Data::DateTime(dt) => excel_datetime_to_string(dt.as_f64()),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Error(e) => format!("#ERROR{e:?}"),
    }
}

/// Excel serial date (1900 system) → `"YYYY-MM-DD HH:MM:SS"`, the format the
/// date parser handles first.
fn excel_datetime_to_string(serial: f64) -> String {
    const EXCEL_EPOCH_IN_UNIX_DAYS: i64 = 25_569; // 1899-12-30 → 1970-01-01
    let days = serial.floor() as i64 - EXCEL_EPOCH_IN_UNIX_DAYS;
    let fraction = serial - serial.floor();
    let (year, month, day) = crate::parse::civil_from_days(days);
    let seconds = ((fraction * 86_400.0).round() as u64).min(86_399);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
        seconds / 3600,
        (seconds % 3600) / 60,
        seconds % 60
    )
}

/// Removes a UTF-8 BOM if present (`utf-8-sig` equivalent).
fn strip_bom(bytes: Vec<u8>) -> Vec<u8> {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        bytes[3..].to_vec()
    } else {
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TempDir;

    #[test]
    fn classifies_headers_by_keyword() {
        let header = StringRecord::from(vec![
            "Share Published",
            "Commentary",
            "Impressions",
            "Clicks",
            "Reactions",
            "Comments",
        ]);
        let roles = classify_headers(&header);
        assert_eq!(roles["date"], 0);
        assert_eq!(roles["impressions"], 2);
        assert_eq!(roles["reactions"], 4);
        assert_eq!(roles["clicks"], 3);
        assert!(!roles.contains_key("views"));
    }

    #[test]
    fn date_detection_avoids_generic_views() {
        let header = StringRecord::from(vec!["Date", "Video Views", "Profile Views"]);
        let roles = classify_headers(&header);
        assert_eq!(roles["views"], 2);
    }

    #[test]
    fn reads_semicolon_csv_with_bom() {
        let temp = TempDir::new().expect("temp dir");
        let path = temp.path().join("export.csv");
        fs::write(&path, "\u{feff}Date;Impressions\n2024-05-05;12\n").expect("write csv");
        let table = read_csv_rows(&path).expect("table");
        assert_eq!(table.header.get(0), Some("Date"));
        assert_eq!(table.rows[0].get(1), Some("12"));
    }

    #[test]
    fn keeps_going_on_undecodable_csv() {
        let temp = TempDir::new().expect("temp dir");
        let path = temp.path().join("bad.csv");
        fs::write(&path, b"Date,Value\n2024-05-05,\xFF\n").expect("write csv");
        let table = read_csv_rows(&path).expect("lossily decoded table");
        assert_eq!(table.rows.len(), 1);
    }

    #[test]
    fn reads_xlsx_first_sheet() {
        let temp = TempDir::new().expect("temp dir");
        let path = temp.path().join("export.xlsx");
        write_minimal_xlsx(
            &path,
            &[("A1", "Date"), ("B1", "Impressions"), ("A2", "2024-05-05")],
            &("B2", 12.0),
        )
        .expect("write xlsx");
        let table = read_xlsx_rows(&path).expect("table");
        assert_eq!(table.header.get(0), Some("Date"));
        assert_eq!(table.rows[0].get(1), Some("12"));
    }

    /// Writes a minimal single-sheet XLSX (a ZIP of small XML parts) so the
    /// XLSX reading path can be tested without a spreadsheet-writing crate.
    fn write_minimal_xlsx(
        path: &Path,
        strings: &[(&str, &str)],
        float: &(&str, f64),
    ) -> std::io::Result<()> {
        use std::io::Write;

        let content_types = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
<Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\
</Types>";
        let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
</Relationships>";
        let workbook = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
<sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets>\
</workbook>";
        let workbook_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
</Relationships>";
        let mut sheet = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>",
        );
        for (cell, text) in strings {
            sheet.push_str(&format!(
                "<c r=\"{cell}\" t=\"inlineStr\"><is><t>{text}</t></is></c>"
            ));
        }
        let (cell, value) = float;
        sheet.push_str(&format!(
            "<c r=\"{cell}\"><v>{value}</v></c></sheetData></worksheet>"
        ));

        let file = fs::File::create(path)?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut add = |name: &str, content: &str| -> std::io::Result<()> {
            zip.start_file(name, options)
                .map_err(std::io::Error::other)?;
            zip.write_all(content.as_bytes())
        };
        add("[Content_Types].xml", content_types)?;
        add("_rels/.rels", root_rels)?;
        add("xl/workbook.xml", workbook)?;
        add("xl/_rels/workbook.xml.rels", workbook_rels)?;
        add("xl/worksheets/sheet1.xml", &sheet)?;
        zip.finish().map_err(std::io::Error::other)?;
        Ok(())
    }
}

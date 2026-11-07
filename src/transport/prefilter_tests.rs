use super::admits;

#[test]
fn transport_prefilter_ac_1_every_catalogue_word_obeys_identifier_boundaries() {
    for word in super::catalogue::prefilter_words() {
        assert!(admits(word), "{word}");
        assert!(admits(&format!("({word})")), "{word}");
        assert!(!admits(&format!("_{word}2")), "{word}");
        assert!(admits(&format!("中_{word}2文")), "{word}");
    }
}

#[test]
fn transport_prefilter_ac_1_longer_identifiers_do_not_admit_a_file() {
    for source in [
        "",
        "Business",
        "ServiceBus",
        "IBusinessRule",
        "SetEntityName",
        "AddMassTransitExtras",
        "Größe",
        "_IBus",
        "IBus2",
        "2IBus",
        "IBus_",
    ] {
        assert!(!admits(source), "{source:?}");
    }
}

#[test]
fn transport_prefilter_ac_1_whole_identifiers_admit_a_file() {
    for source in [
        "IBus",
        "ConsumeContext<T>",
        "MassTransit.IBus",
        "@IBus",
        "nameof(IBus)",
        "// IBus",
        "\"IBus\"",
        "IBus ",
        " IBus",
        "[EntityName(",
        "Business;IBus",
        "IBus\0Business",
    ] {
        assert!(admits(source), "{source:?}");
    }
}

#[test]
fn transport_prefilter_ac_1_doubtful_runs_admit_only_catalogue_substrings() {
    for source in ["IBusÄ", "ÄIBus", "中IBus文", "\\u0049Bus", "\\ServiceBus"] {
        assert!(admits(source), "{source:?}");
    }
    for source in [
        "Größe",
        "\\u0041lpha",
        "中Parcel文",
        "u0049Bus",
        "\\;ServiceBus",
    ] {
        assert!(!admits(source), "{source:?}");
    }
}

#[test]
#[ignore = "manual scale probe using PREFILTER_FILES"]
fn transport_prefilter_ac_4_count_admitted_files() {
    let list = std::env::var_os("PREFILTER_FILES").expect("PREFILTER_FILES names a file list");
    let files = std::fs::read_to_string(list).expect("read file list");
    let mut total = 0;
    let mut admitted = 0;
    for path in files.lines() {
        let bytes = std::fs::read(path).expect("read source file");
        total += 1;
        admitted += usize::from(admits(&String::from_utf8_lossy(&bytes)));
    }
    println!("files={total} admitted={admitted}");
}

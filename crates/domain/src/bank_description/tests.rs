use super::*;

/// The spec's example, as the guide shows it.
pub(crate) const EXAMPLE: &str = include_str!("example.yaml");

fn yaml(text: &str) -> Result<BankDescription, DescriptionError> {
    BankDescription::read(text.as_bytes(), DescriptionSyntax::Yaml)
}

fn json(text: &str) -> Result<BankDescription, DescriptionError> {
    BankDescription::read(text.as_bytes(), DescriptionSyntax::Json)
}

/// The example with `from` replaced by `to` (which must be there).
fn changed(from: &str, to: &str) -> String {
    assert!(EXAMPLE.contains(from), "{from}");
    EXAMPLE.replacen(from, to, 1)
}

#[test]
fn the_specs_example_reads() {
    let description = yaml(EXAMPLE).unwrap();
    assert_eq!(description.name, "Example Archive");
    assert_eq!(description.version, 1);
    assert_eq!(
        description.kinds,
        vec![FoundKind::Picture, FoundKind::Footage]
    );
    assert_eq!(description.kind_value(FoundKind::Footage), Some("video"));
    assert_eq!(
        description.search.key,
        Some(KeySpot {
            place: KeyPlace::Header,
            name: "Authorization".into(),
            prefix: "Key ".into(),
        })
    );
    assert_eq!(description.results, "/items");
    assert_eq!(description.fields.author.as_deref(), Some("/creator/name"));
    assert_eq!(description.hosts.len(), 2);
    assert_eq!(description.search_host(), "api.archive.example.org");
    assert_eq!(description.cache_hours, 24);
    assert_eq!(
        description.licence_of("  BY-4.0 "),
        LicenceReading::Known(LicenceCode::CcBy(crate::CcVersion::V4_0))
    );
    assert_eq!(description.licence_of("by-nc"), LicenceReading::Unknown);
    assert!(description.allows("https://files.archive.example.org/a.jpg"));
    assert!(!description.allows("https://files.archive.example.org.evil.test/a.jpg"));
}

#[test]
fn json_with_the_same_layout_reads_the_same() {
    let text = r#"{
        "format": 1, "name": "Example Archive", "version": 1,
        "home": "https://archive.example.org", "kinds": ["picture", "footage"],
        "search": {
            "url": "https://api.archive.example.org/search?q={query}&page={page}&per_page={per_page}&type={kind}",
            "kind_values": {"picture": "image", "footage": "video"},
            "key": {"in": "header", "name": "Authorization", "prefix": "Key "}
        },
        "results": "/items",
        "fields": {"id": "/id", "title": "/title", "author": "/creator/name",
            "author_page": "/creator/url", "page": "/url", "thumbnail": "/preview/small",
            "file": "/files/original", "width": "/width", "height": "/height",
            "seconds": "/duration", "licence": "/license"},
        "licences": {"cc0": "cc0", "by-4.0": "cc-by-4.0", "pdm": "public-domain"},
        "hosts": ["api.archive.example.org", "files.archive.example.org"],
        "requests_per_minute": 30, "cache_hours": 24
    }"#;
    assert_eq!(json(text).unwrap(), yaml(EXAMPLE).unwrap());
}

#[test]
fn bardo_writes_yaml_that_reads_back_the_same() {
    let description = yaml(EXAMPLE).unwrap();
    let written = description.to_yaml();
    assert_eq!(yaml(&written).unwrap(), description);
    // A name with quotes and a backslash survives too.
    let odd = yaml(&changed(
        "name: Example Archive",
        r#"name: 'Archive "Ö" \ two'"#,
    ))
    .unwrap();
    assert_eq!(yaml(&odd.to_yaml()).unwrap(), odd);
}

#[test]
fn the_file_kind_is_told_by_its_extension() {
    assert_eq!(
        DescriptionSyntax::of_file("bank.YAML"),
        Some(DescriptionSyntax::Yaml)
    );
    assert_eq!(
        DescriptionSyntax::of_file("bank.yml"),
        Some(DescriptionSyntax::Yaml)
    );
    assert_eq!(
        DescriptionSyntax::of_file("a.b.json"),
        Some(DescriptionSyntax::Json)
    );
    assert_eq!(DescriptionSyntax::of_file("bank.txt"), None);
    assert_eq!(DescriptionSyntax::of_file("yaml"), None);
}

#[test]
fn a_file_over_64_kb_or_not_text_is_refused() {
    let big = format!("{EXAMPLE}\n#{}", "x".repeat(DESCRIPTION_MAX_BYTES));
    assert_eq!(yaml(&big), Err(DescriptionError::TooLarge));
    assert_eq!(
        BankDescription::read(&[0xff, 0xfe, 0x00], DescriptionSyntax::Yaml),
        Err(DescriptionError::NotText)
    );
}

#[test]
fn unknown_and_duplicate_keys_are_refused() {
    assert_eq!(
        yaml(&format!("{EXAMPLE}colour: red\n")),
        Err(DescriptionError::Unknown {
            at: "colour".into()
        })
    );
    assert_eq!(
        yaml(&changed(
            "  title: /title\n",
            "  title: /title\n  rating: /stars\n"
        )),
        Err(DescriptionError::Unknown {
            at: "fields.rating".into()
        })
    );
    assert_eq!(
        yaml(&changed(
            "  title: /title\n",
            "  title: /title\n  title: /name\n"
        )),
        Err(DescriptionError::Duplicate {
            at: "fields.title".into()
        })
    );
    assert_eq!(
        json(r#"{"format": 1, "name": "A", "name": "B"}"#),
        Err(DescriptionError::Duplicate { at: "name".into() })
    );
    // Licence values match after folding case: two spellings are one.
    assert_eq!(
        yaml(&changed("  cc0: cc0\n", "  cc0: cc0\n  CC0: cc0\n")),
        Err(DescriptionError::Duplicate {
            at: "licences.CC0".into()
        })
    );
}

#[test]
fn yaml_features_beyond_plain_data_are_refused() {
    assert_eq!(
        yaml(&changed("home: https", "home: &h https")),
        Err(DescriptionError::Feature(YamlFeature::Anchor))
    );
    let alias = changed("  id: /id\n", "  id: &i /id\n  title2: *i\n");
    assert!(matches!(
        yaml(&alias),
        Err(DescriptionError::Feature(
            YamlFeature::Anchor | YamlFeature::Alias
        ))
    ));
    assert_eq!(
        yaml(&changed("name: Example", "name: !!str Example")),
        Err(DescriptionError::Feature(YamlFeature::Tag))
    );
    assert_eq!(
        yaml(&format!("{EXAMPLE}---\nformat: 1\n")),
        Err(DescriptionError::Feature(YamlFeature::Documents))
    );
}

#[test]
fn a_file_that_cannot_be_parsed_says_where() {
    assert!(matches!(
        yaml("format: 1\nname: [unclosed\n"),
        Err(DescriptionError::Syntax { line: Some(_) })
    ));
    assert!(matches!(
        json("{\"format\": 1,\n\"name\": }"),
        Err(DescriptionError::Syntax { line: Some(2) })
    ));
    assert_eq!(
        yaml("- a\n- b\n"),
        Err(DescriptionError::Wrong { at: String::new() })
    );
}

#[test]
fn only_format_1_is_read() {
    assert_eq!(
        yaml(&changed("format: 1", "format: 2")),
        Err(DescriptionError::Format { found: "2".into() })
    );
    // The right format written as text, or as a decimal, is the wrong
    // type, not another format.
    assert_eq!(
        yaml(&changed("format: 1", "format: \"1\"")),
        Err(DescriptionError::Wrong {
            at: "format".into()
        })
    );
    let json_example = |format: &str| {
        format!(
            "{{\"format\": {format}, \"name\": \"A\", \"version\": 1, \"home\": \"https://a.example.org\", \"kinds\": [\"picture\"], \"search\": {{\"url\": \"https://a.example.org/s?q={{query}}\"}}, \"results\": \"/items\", \"fields\": {{\"id\": \"/id\", \"page\": \"/page\", \"thumbnail\": \"/t\", \"file\": \"/f\", \"licence\": \"/l\"}}, \"licences\": {{\"cc0\": \"cc0\"}}, \"hosts\": [\"a.example.org\"]}}"
        )
    };
    json(&json_example("1")).unwrap();
    assert!(json(&json_example("1.0")).is_err());
    assert!(yaml(&changed("version: 1 ", "version: +1 ")).is_err());
}

#[test]
fn required_parts_are_said_missing() {
    for (line, at) in [
        ("  id: /id\n", "fields.id"),
        ("  page: /url\n", "fields.page"),
        ("  thumbnail: /preview/small\n", "fields.thumbnail"),
        ("  file: /files/original\n", "fields.file"),
        ("  licence: /license\n", "fields.licence"),
        (
            "results: /items     # where the list of results is in the response\n",
            "results",
        ),
    ] {
        assert_eq!(
            yaml(&changed(line, "")),
            Err(DescriptionError::Missing { at: at.into() }),
            "{at}"
        );
    }
    // The optional fields may be left out.
    let lean = changed("  title: /title\n", "")
        .replacen("  seconds: /duration\n", "", 1)
        .replacen("requests_per_minute: 30\n", "", 1);
    let description = yaml(&lean).unwrap();
    assert_eq!(description.fields.title, None);
    assert_eq!(description.requests_per_minute, REQUESTS_PER_MINUTE_DEFAULT);
}

#[test]
fn every_address_is_https_and_every_host_is_listed() {
    assert_eq!(
        yaml(&changed(
            "url: https://api.archive",
            "url: http://api.archive"
        )),
        Err(DescriptionError::NotHttps {
            at: "search.url".into()
        })
    );
    assert_eq!(
        yaml(&changed("home: https://archive", "home: ftp://archive")),
        Err(DescriptionError::NotHttps { at: "home".into() })
    );
    assert_eq!(
        yaml(&changed("  - api.archive.example.org\n", "")),
        Err(DescriptionError::HostNotListed {
            host: "api.archive.example.org".into()
        })
    );
    for (host, why) in [
        ("127.0.0.1", HostRefusal::IpLiteral),
        ("0x7f.0.0.1", HostRefusal::IpLiteral),
        ("127.0.0.0x1", HostRefusal::IpLiteral),
        ("files.example.123", HostRefusal::IpLiteral),
        ("[::1]", HostRefusal::IpLiteral),
        ("localhost", HostRefusal::Local),
        ("files.localhost", HostRefusal::Local),
        ("nas.local", HostRefusal::Local),
        ("*.example.org", HostRefusal::Wildcard),
        ("i.ytimg.com", HostRefusal::Network),
        ("video.twimg.com", HostRefusal::Network),
        ("no_underscores.example", HostRefusal::Malformed),
        ("nodot", HostRefusal::Malformed),
    ] {
        let text = changed(
            "  - files.archive.example.org\n",
            &format!("  - \"{host}\"\n"),
        );
        match yaml(&text) {
            Err(DescriptionError::HostRefused { why: found, .. }) => {
                assert_eq!(found, why, "{host}")
            }
            other => panic!("{host}: {other:?}"),
        }
    }
    // A user, a port or a placeholder in the host is not the bank's own
    // address.
    for url in [
        "https://me@api.archive.example.org/s?q={query}&type={kind}",
        "https://api.archive.example.org:8443/s?q={query}&type={kind}",
        "https://{query}.archive.example.org/s?type={kind}",
    ] {
        let text = changed(
            "url: https://api.archive.example.org/search?q={query}&page={page}&per_page={per_page}&type={kind}",
            &format!("url: \"{url}\""),
        );
        assert!(yaml(&text).is_err(), "{url}");
    }
}

#[test]
fn the_template_holds_only_known_placeholders_and_no_literal_key() {
    let with = |url: &str| {
        yaml(&changed(
            "url: https://api.archive.example.org/search?q={query}&page={page}&per_page={per_page}&type={kind}",
            &format!("url: \"{url}\""),
        ))
    };
    assert_eq!(
        with("https://api.archive.example.org/s?q={query}&type={kind}&sort={order}"),
        Err(DescriptionError::Placeholder {
            found: "{order}".into()
        })
    );
    assert_eq!(
        with("https://api.archive.example.org/s?type={kind}"),
        Err(DescriptionError::NoQuery)
    );
    // A parameter's name is read as the server reads it.
    assert!(matches!(
        with("https://api.archive.example.org/s?q={query}&type={kind}&api%4Bey=abc"),
        Err(DescriptionError::LiteralKey { .. })
    ));
    assert!(matches!(
        with("https://api.archive.example.org/s?q={query}&type={kind}&password=abc"),
        Err(DescriptionError::LiteralKey { .. })
    ));
    assert_eq!(
        with("https://api.archive.example.org/s?q={query}&type={kind}&api_key=abc123"),
        Err(DescriptionError::LiteralKey {
            parameter: "api_key".into()
        })
    );
    assert_eq!(
        with("https://api.archive.example.org/s?q={query}&type={kind}&Access_Token=x"),
        Err(DescriptionError::LiteralKey {
            parameter: "access_token".into()
        })
    );
    // A parameter whose name says key may hold a placeholder.
    assert!(with("https://api.archive.example.org/s?keywords={query}&type={kind}").is_ok());
    // Two kinds are told apart only by `{kind}`.
    assert_eq!(
        with("https://api.archive.example.org/s?q={query}"),
        Err(DescriptionError::Kind)
    );
}

#[test]
fn a_key_goes_only_where_a_key_may_go() {
    for header in ["Host", "Cookie", "Proxy-Authorization", "user-agent"] {
        assert_eq!(
            yaml(&changed("name: Authorization", &format!("name: {header}"))),
            Err(DescriptionError::KeyHeader {
                name: header.into()
            }),
            "{header}"
        );
    }
    let in_query = changed("in: header", "in: query")
        .replacen("    prefix: \"Key \"\n", "", 1)
        .replacen("name: Authorization", "name: api_key", 1);
    let description = yaml(&in_query).unwrap();
    assert_eq!(
        description.search.key.as_ref().map(|key| key.place),
        Some(KeyPlace::Query)
    );
    // The template may not also name the key's parameter.
    let twice = in_query.replacen("&type={kind}", "&type={kind}&api_key=", 1);
    assert_eq!(
        yaml(&twice),
        Err(DescriptionError::LiteralKey {
            parameter: "api_key".into()
        })
    );
}

#[test]
fn a_licence_maps_only_to_a_code_bardo_offers_for_any_bank() {
    assert_eq!(
        yaml(&changed("  pdm: public-domain", "  pdm: public-domian")),
        Err(DescriptionError::LicenceUnknown {
            value: "pdm".into(),
            code: "public-domian".into()
        })
    );
    for refused in [
        "cc-by-nc-4.0",
        "cc-by-nd-3.0",
        "pexels",
        "pixabay",
        "us-gov",
    ] {
        assert_eq!(
            yaml(&changed(
                "  pdm: public-domain",
                &format!("  pdm: {refused}")
            )),
            Err(DescriptionError::LicenceRefused {
                value: "pdm".into(),
                code: refused.into()
            }),
            "{refused}"
        );
    }
    // ShareAlike may be mapped: offering it is the user's choice.
    assert!(yaml(&changed("  pdm: public-domain", "  pdm: cc-by-sa-4.0")).is_ok());
}

#[test]
fn pointers_names_and_limits_are_checked() {
    assert_eq!(
        yaml(&changed("  id: /id", "  id: id")),
        Err(DescriptionError::Wrong {
            at: "fields.id".into()
        })
    );
    assert_eq!(
        yaml(&changed("  id: /id", "  id: /a~2b")),
        Err(DescriptionError::Wrong {
            at: "fields.id".into()
        })
    );
    assert!(yaml(&changed("  id: /id", "  id: /a~1b/0")).is_ok());
    assert_eq!(
        yaml(&changed("name: Example Archive", "name: Pexels")),
        Err(DescriptionError::BuiltInName {
            name: "Pexels".into()
        })
    );
    assert_eq!(
        yaml(&changed("name: Example Archive", "name: \"<b>@bank</b>\"")),
        Err(DescriptionError::Wrong { at: "name".into() })
    );
    assert_eq!(
        yaml(&changed(
            "requests_per_minute: 30",
            "requests_per_minute: 0"
        )),
        Err(DescriptionError::Wrong {
            at: "requests_per_minute".into()
        })
    );
    assert_eq!(
        yaml(&changed("cache_hours: 24", "cache_hours: 1000")),
        Err(DescriptionError::Wrong {
            at: "cache_hours".into()
        })
    );
    assert_eq!(
        yaml(&changed("version: 1 ", "version: one ")),
        Err(DescriptionError::Wrong {
            at: "version".into()
        })
    );
    assert_eq!(
        yaml(&changed(
            "kinds: [picture, footage]",
            "kinds: [picture, sound]"
        )),
        Err(DescriptionError::Wrong {
            at: "kinds.1".into()
        })
    );
}

#[test]
fn a_claim_keeps_the_description_and_the_raw_value() {
    let description = yaml(EXAMPLE).unwrap();
    let raw = claim_json(&description, &serde_json::json!(" by-4.0 "));
    let (name, mapping) = read_claim(&raw).unwrap();
    assert_eq!(name, "Example Archive");
    assert_eq!(mapping.description, "Example Archive");
    assert_eq!(mapping.version, "1");
    assert_eq!(mapping.raw_value, "by-4.0");
    let list = claim_json(&description, &serde_json::json!(["cc0", "pdm"]));
    assert_eq!(read_claim(&list).unwrap().1.raw_value, "cc0, pdm");
    // A built-in bank's metadata is no claim.
    assert_eq!(
        read_claim(r#"{"license":"Pexels License","url":"https://www.pexels.com/license/"}"#),
        None
    );
}

#[test]
fn a_custom_bank_fetches_only_from_its_hosts_on_the_default_port() {
    let description = yaml(EXAMPLE).unwrap();
    assert!(description.allows("https://files.archive.example.org/a.jpg"));
    assert!(description.allows("https://files.archive.example.org:443/a.jpg"));
    assert!(!description.allows("https://files.archive.example.org:22/a.jpg"));
    assert!(!description.allows("https://user@files.archive.example.org/a.jpg"));
    assert!(!description.allows("https://elsewhere.example.org/a.jpg"));
}

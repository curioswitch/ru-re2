// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Estimated program sizes, which only have to be close to RE2's. If a
//! common kind of pattern is estimated badly, add several of that kind.

use ru_re2::__re2::{Encoding, Options, compile};

/// Patterns with the values of RE2's `ProgramSize` and `ReverseProgramSize`.
const SIZES: &[(&str, usize, usize)] = &[
    // Literals, anchors and repetition.
    ("", 4, 4),
    ("foo", 7, 7),
    ("test_counter-1", 18, 18),
    ("^", 2, 4),
    ("^/rides$", 4, 2),
    ("^/path%20with%20spaces$", 4, 2),
    (r"^/users/\d+$", 6, 4),
    (r"^/users/\d+/chargeaccounts$", 21, 19),
    (".*", 12, 12),
    (r".*\.envoyproxy\.io", 26, 26),
    (".*disallowed.*", 30, 30),
    ("a100.*|.*h100_80gb.*|.*h200.*", 66, 66),
    (r"^cluster\.((.*?)\.)", 17, 17),
    ("^/new(.*?)_endpoint(.*)$", 33, 31),
    ("/status/200(/.*)?$", 27, 25),
    (r"(^.*)/(\d{4})$", 19, 19),
    ("^.*//.*$", 20, 21),
    (r"^/test/\d+$", 6, 4),
    // Classes and counted repetition.
    ("[aeioe]", 8, 8),
    ("/[^c][au]t", 16, 16),
    (r"\d+[02468]", 11, 11),
    ("(?i)^[a-z0-9]+$", 10, 13),
    (r"^[^\x00\x0A\x0D]+$", 12, 15),
    (r"^[^\x00-\x08\x0A-\x1F\x7F]*$", 10, 11),
    ("^:?[0-9a-zA-Z!#$%&'*+-.^_|~`]+$", 12, 18),
    (
        r"^[A-Za-z_][A-Za-z_0-9]*(\.[A-Za-z_][A-Za-z_0-9]*)*$",
        16,
        17,
    ),
    ("^[A-Za-z0-9]{3,16}$", 47, 47),
    ("^[0-7][0-9A-HJKMNP-TV-Za-hjkmnp-tv-z]{25}$", 153, 153),
    (
        "^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$",
        70,
        70,
    ),
    (r"^(\+\d{1,2}\s)?\(?\d{3}\)?[\s.-]\d{3}[\s.-]\d{4}$", 34, 34),
    (r"10(\.[0-9]{1,3}){3}", 30, 30),
    (
        r"^[a-zA-Z0-9.!#$%&'*+/=?^_`{|}~-]+@[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(?:\.[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?)*$",
        510,
        511,
    ),
    // Alternatives that share a prefix.
    ("(?:text|application)/.*", 28, 28),
    ("h(a|b)", 8, 8),
    (
        "^(?:/api/v1/organizations/users|/api/v1/organizations/orders)$",
        15,
        13,
    ),
    (
        r"^(?:node1|node2|node3|node4|node5|node6|node7|node8|node9)\.example\.com$",
        17,
        15,
    ),
    (
        "us-east-1|us-east-2|us-west-1|us-west-2|eu-west-1|eu-west-2|eu-west-3|eu-central-1",
        37,
        37,
    ),
    (
        "^(?:/login/v1|/login/v2|/login/v3|/users/v1|/users/v2|/users/v3|/orders/v1|/orders/v2)$",
        29,
        27,
    ),
    (
        "^(?:/[a-z]{2}/products|/[a-z]{2}/projects|/[a-z]{2}/orders|/[a-z]{2}/users|/[a-z]{2}/help|/[a-z]{2}/about|/[a-z]{2}/terms|/[a-z]{2}/privacy)$",
        52,
        50,
    ),
    (
        "^(?:/[a-z]{2}-[a-z]{2}/products|/[a-z]{2}-[a-z]{2}/orders|/[a-z]{2}-[a-z]{2}/users|/[a-z]{2}-[a-z]{2}/help)$",
        33,
        31,
    ),
    // Classes inside a literal.
    ("^/api/v[13]/users/profile/[0-9]+$", 23, 21),
    ("^/api[-_]gateway/v1/service/users/.*", 39, 39),
    (r"^us[-_]east[-_]1\.compute\.example\.com$", 33, 31),
    ("^/api/[Vv]1/users/profile/[0-9]+$", 23, 21),
    ("^2024[-_]12[-_]31[-_][0-9]{2}[-_][0-9]{2}$", 20, 18),
    // Tables of routes and hosts, some near the limit of 100.
    (
        "^(?:/[a-z]+/accounts|/[a-z]+/export|/[a-z]+/reports|/[a-z]+/users|/[a-z]+/login|/[a-z]+/carts)(?::[0-9]+)?$",
        69,
        67,
    ),
    (
        "^(/[a-z]+/images|/[a-z]+/search|/[a-z]+/orders|/[a-z]+/carts|/[a-z]+/users|/[a-z]+/accounts|/[a-z]+/logout|/[a-z]+/metrics)$",
        86,
        86,
    ),
    (
        r"^(?:/[a-z]+/export/([^/]+)|/[a-z]+/logout/\d+|/[a-z]+/orders/.*|/[a-z]+/items/.*|/[a-z]+/accounts/[^/]+)(?::[0-9]+)?$",
        107,
        105,
    ),
    (
        r"^(?:/[a-z]+/admin(\?.*)?|/[a-z]+/items(?:/.*)?|/[a-z]+/images)(?::[0-9]+)?$",
        60,
        58,
    ),
    (
        "/[a-z]+/search/[^/]+|/[a-z]+/payments/[^/]+|/[a-z]+/tokens|/[a-z]+/static/[^/]+|/[a-z]+/users",
        89,
        89,
    ),
    (
        r"^(?:/v1/static(?:/.*)?|/v1/users\.(?:js|css|png)|/v1/payments/.*|/v1/accounts/?|/v1/export/\d+)$",
        73,
        71,
    ),
    (
        "^(/health|/items|/tokens|/payments|/logout|/carts|/users|/metrics|/orders|/export|/static|/search|/invoices)$",
        84,
        84,
    ),
    (
        "^(?:/admin|/tokens|/accounts|/messages/.*|/static/.*|/search/[^/]+|/users/.*)",
        88,
        88,
    ),
    (
        r".*\.items\.example\.net|.*\.login\.example\.net|.*\.orders\.example\.com",
        86,
        86,
    ),
    (
        r"^(?:[a-z0-9-]+\.invoices\.example\.com|[a-z0-9-]+\.login\.example\.com|[a-z0-9-]+\.messages\.example\.net)(?::[0-9]+)?$",
        82,
        82,
    ),
    (
        r"^((?:[^.]+\.)?metrics\.example\.com|(?:[^.]+\.)?sessions\.example\.net|(?:[^.]+\.)?logout\.example\.net|(?:[^.]+\.)?items\.example\.net)$",
        126,
        126,
    ),
    (
        r"^(?:metrics\.example\.com|export\.example\.org|sessions\.example\.net|images\.example\.net|logout\.example\.com)",
        95,
        97,
    ),
    (
        r"^(health\.example\.org|images\.example\.org|admin\.example\.net|logout\.example\.net)$",
        75,
        75,
    ),
];

/// The same with `case_sensitive` turned off.
const FOLDED: &[(&str, usize, usize)] = &[
    ("^/api/v1/catalog/category/[0-9]+$", 6, 4),
    (
        "^(?:/api/v2/login|/api/v2/logout|/api/v2/payment|/health)$",
        32,
        30,
    ),
    (
        "/healthz|/organizations/one|/organizations/two|/organizations/abc|/organizations/def",
        40,
        40,
    ),
    (
        "^(?:/[a-z]+/items/.*|/[a-z]+/search/.*|/[a-z]+/metrics/[^/]+)(?::[0-9]+)?$",
        91,
        89,
    ),
    (
        r"^(/[a-z]+/carts/\d+|/[a-z]+/users/?|/[a-z]+/admin(\?.*)?|/[a-z]+/search/?)$",
        90,
        90,
    ),
    (
        r"(?:[^.]+\.)?accounts\.example\.net|(?:[^.]+\.)?login\.example\.org|(?:[^.]+\.)?static\.example\.org|(?:[^.]+\.)?admin\.example\.com",
        128,
        128,
    ),
    (
        r"^(static\.example\.org|images\.example\.net|sessions\.example\.net|tokens\.example\.com)$",
        95,
        95,
    ),
];

const LATIN1: &[(&str, usize, usize)] = &[
    (
        r"^(?:/[a-z]+/export/[^/]+|/[a-z]+/payments(?:/.*)?|/[a-z]+/health(\?.*)?|/[a-z]+/invoices/([^/]+))(?::[0-9]+)?$",
        75,
        73,
    ),
    (
        "^(/v1/export|/v1/images/.*|/v1/sessions/.*|/v1/accounts/.*|/v1/users/[^/]+|/v1/health/[^/]+|/v1/items/.*|/v1/carts/.*)$",
        87,
        87,
    ),
    (
        r"^(?:.*\.payments\.example\.org|.*\.search\.example\.com|.*\.messages\.example\.com)$",
        72,
        72,
    ),
];

fn check(options: &Options, patterns: &[(&str, usize, usize)]) {
    for &(pattern, forward, reverse) in patterns {
        let engine = compile(pattern.as_bytes(), options).unwrap();
        for (estimate, re2) in [
            (engine.program_size(), forward),
            (engine.reverse_program_size(), reverse),
        ] {
            // A few instructions are a large share of a small program.
            let tolerance = (re2 * 15 / 100).max(6);
            assert!(
                estimate.abs_diff(re2) <= tolerance,
                "{pattern:?} with {options:?}: estimated {estimate}, RE2 has {re2}"
            );
        }
    }
}

#[test]
fn close_to_re2() {
    let default = Options::default();
    check(&default, SIZES);
    let fold = Options {
        case_sensitive: false,
        ..default
    };
    check(&fold, FOLDED);
    let latin1 = Options {
        encoding: Encoding::Latin1,
        ..default
    };
    check(&latin1, LATIN1);
}

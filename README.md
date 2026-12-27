# BimRailsBCF

Read, edit and write BCF files in Python and Rust.

[BCF](https://github.com/buildingSMART/BCF-XML/blob/release_3_0/Documentation/README.md)
(BIM Collaboration Format) is the format of buildingSMART for issues in IFC models. IFC is the open format for
building models. A BCF file can say, for example, that a duct runs through a beam, show the place with a picture
and a camera, and name the person who has to solve it. BimRailsBCF reads BCF 2.0, 2.1 and 3.0 and writes
[BCF 2.1 and 3.0](https://github.com/scholz-solutions/BimRailsBCF/blob/main/docs/bcf/README.md#versions).

It can:

- read files, also with mistakes
- find and change topics, comments, viewpoints and their parts at any depth
- write files that are valid by the schemas of BCF
- list what is missing or wrong in a document
- convert documents between BCF 2.1 and 3.0
- compare two documents, and merge the copies of several people
- read and write the [JSON of the BCF API](https://github.com/scholz-solutions/BimRailsBCF/blob/main/docs/guide.md#exchange-topics-with-a-server),
  with which programs talk to a BCF server

It does not read IFC files, make pictures of a model or connect to a server.

## Installation

There is no release yet, so both packages are built from source. This requires
Git and [Rust](https://rustup.rs) 1.88 or later. The Python package needs Python 3.11 or later:

```bash
pip install "git+https://github.com/scholz-solutions/BimRailsBCF#subdirectory=bindings/python"
```

For Rust, add the crate to `Cargo.toml`:

```toml
[dependencies]
bimrails-bcf = { git = "https://github.com/scholz-solutions/BimRailsBCF" }
```

## Usage

This example reports a clash to a colleague and writes the file:

```python
import uuid
from datetime import UTC, datetime
from pathlib import Path

import bimrails_bcf as bcf

clash = bcf.Topic(
    guid=str(uuid.uuid4()),
    title="Duct runs through a beam",
    topic_type="Clash",
    topic_status="Open",
    creation_date=datetime.now(UTC),
    creation_author="anna@example.com",
    assigned_to="ben@example.com",
)
document = bcf.Document(version="2.1", topics=[clash])
for notice in document.notices():
    print(notice)  # nothing here, because the document is complete
Path("clash.bcf").write_bytes(document.to_bcf())
```

The types are the same in Rust. This program reads the file and lists the titles of its topics:

```rust
use std::error::Error;
use std::fs;

use bimrails_bcf::Document;

fn main() -> Result<(), Box<dyn Error>> {
    let document = Document::from_bcf(fs::read("clash.bcf")?)?;
    for topic in &document.topics {
        println!("{}", topic.title.as_deref().unwrap_or("no title"));
    }
    for notice in document.notices() {
        println!("{notice}");
    }
    Ok(())
}
```

## Documentation

- [User guide](https://github.com/scholz-solutions/BimRailsBCF/blob/main/docs/guide.md): the functions with examples, also for Rust
- [Python API](https://github.com/scholz-solutions/BimRailsBCF/blob/main/bindings/python/python/bimrails_bcf/_core.pyi): all classes with
  their types; `edit`, `find_all` and `Error` are in
  [`__init__.py`](https://github.com/scholz-solutions/BimRailsBCF/blob/main/bindings/python/python/bimrails_bcf/__init__.py)
- [Model](https://github.com/scholz-solutions/BimRailsBCF/blob/main/docs/model/README.md): diagram of the types and their relations
- [BCF](https://github.com/scholz-solutions/BimRailsBCF/blob/main/docs/bcf/README.md): what the standard is for, its versions, structure and rules
- [Example](https://github.com/scholz-solutions/BimRailsBCF/blob/main/examples/family_house/README.md): BCF files with
  topics about the four models of a family house
- [Architecture](https://github.com/scholz-solutions/BimRailsBCF/blob/main/docs/architecture.md): how the code is organised

## Contributing

[CONTRIBUTING.md](https://github.com/scholz-solutions/BimRailsBCF/blob/main/CONTRIBUTING.md) explains the development setup and the rules for
tests. Please report security problems as described in the
[security policy](https://github.com/scholz-solutions/BimRailsBCF/blob/main/.github/SECURITY.md).
Everyone who takes part follows the [code of conduct](https://github.com/scholz-solutions/BimRailsBCF/blob/main/.github/CODE_OF_CONDUCT.md). The
[accessibility statement](https://github.com/scholz-solutions/BimRailsBCF/blob/main/.github/ACCESSIBILITY.md) lists known barriers and says how to
report others.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](https://github.com/scholz-solutions/BimRailsBCF/blob/main/LICENSE-APACHE) or
  <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](https://github.com/scholz-solutions/BimRailsBCF/blob/main/LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.

The schemas of BCF and their documentation are copyrighted by buildingSMART International Ltd.
([license](https://github.com/buildingSMART/BCF-XML/blob/release_3_0/LICENSE)). They are not part of the
library and not covered by its license.

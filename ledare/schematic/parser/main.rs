//! Reads a `ledare.ParseRequest` from stdin and writes a `ledare.ParseResponse`
//! to stdout. A drawing with errors is a successful run with an error in the
//! response; the exit status is nonzero only if the request cannot be read.

use std::io::{Read, Write};

use drawing_proto::ledare;
use prost::Message;

fn to_proto(
    result: Result<schematic_parser::Connectivity, schematic_parser::ParseError>,
) -> ledare::ParseResponse {
    use ledare::parse_response::Result as Response;
    let result = match result {
        Ok(connectivity) => Response::Connectivity(ledare::Connectivity {
            elements: connectivity
                .elements
                .into_iter()
                .map(|element| ledare::DrawnElement {
                    name: element.name,
                    pins: element
                        .pins
                        .into_iter()
                        .map(|pin| ledare::DrawnPin {
                            pin: pin.name,
                            net: pin.net.unwrap_or_default(),
                        })
                        .collect(),
                    line: element.line as i32,
                    column: element.column as i32,
                })
                .collect(),
            labeled_nets: connectivity.labeled_nets,
        }),
        Err(error) => Response::Error(ledare::ParseError {
            message: error.message,
            line: error.line as i32,
            column: error.column as i32,
        }),
    };
    ledare::ParseResponse {
        result: Some(result),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = Vec::new();
    std::io::stdin().read_to_end(&mut input)?;
    let request = ledare::ParseRequest::decode(input.as_slice())?;
    let pin_names = request
        .elements
        .into_iter()
        .map(|element| (element.element, element.pins))
        .collect();
    let response = to_proto(schematic_parser::parse(&request.drawing, &pin_names));
    std::io::stdout().write_all(&response.encode_to_vec())?;
    Ok(())
}

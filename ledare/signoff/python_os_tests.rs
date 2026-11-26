//! The system's errors in Python's classes and words.

use super::*;

#[test]
fn an_error_of_the_system_as_python_raised_it() {
    let missing = std::fs::read("/nonexistent/readings.binpb").unwrap_err();
    assert_eq!(
        os_error(&missing, Path::new("/nonexistent/readings.binpb")),
        (
            "FileNotFoundError",
            "[Errno 2] No such file or directory: '/nonexistent/readings.binpb'".to_string()
        )
    );
    let directory = std::env::temp_dir();
    let written = std::fs::write(&directory, b"").unwrap_err();
    let (class, words) = os_error(&written, &directory);
    assert_eq!(class, "IsADirectoryError");
    assert!(words.starts_with("[Errno 21] Is a directory: '"), "{words}");
    assert_eq!(os_class(13), "PermissionError");
    assert_eq!(os_class(9999), "OSError");
}

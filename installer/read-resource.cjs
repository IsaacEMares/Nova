// Nova.rc has no preprocessor directives. Feed its bytes directly to windres.
process.stdout.write(require("fs").readFileSync("Nova.rc"));

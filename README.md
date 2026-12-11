# green-languages

`green-languages` is a CLI tool that measures the energy use (in Joules) and other performance metrics of whole programs or individual code sections across different programming languages. It provides start/end markers to wrap the code sections you want to measure.

`green-languages` can also track repeated internal runs in a loop to detect performance changes during program runtime, and reports results **per CPU socket** on multi-socket machines.

## Usage

Provide a scenario and enable a performance metric bundle:

```sh
green-languages fibonacci.yml --rapl
```

If the program builds and executes successfully, `measurements.csv` is created in `--output` (default `.`). Progress, warnings and errors are logged to `measurements.log` in the same directory. One row is written per measurement **and socket**:

```csv
scenario,language,test,niceness,affinity,sockets,socket,mode,internal_run,time,pkg,cores,gpu,ram,psys,cycles,l1d_misses,l1i_misses,llc_misses,branch_misses,c1_core_residency,c3_core_residency,c6_core_residency,c7_core_residency,c2_pkg_residency,c3_pkg_residency,c6_pkg_residency,c8_pkg_residency,c10_pkg_residency,ended
fibonacci,c,1,,,,0,process,1,51896,1.21,0.815,0.002,,2.134,,,,,,,,,,,,,,,1772538757758410
```

Run `green-languages --help` for the full option reference.

## Command-Line Options

| Option                                     | Description                                                                                    |
| ------------------------------------------ | ---------------------------------------------------------------------------------------------- |
| `<SCENARIO>...`                            | One or more scenario YAML files to build, run and measure                                      |
| `-o, --output <DIR>`                       | Directory for `measurements.csv`, `measurements.log` and build artifacts (default `.`)         |
| `-i, --internal-runs <N>`                  | Measured repetitions per execution; internal mode only, ignored in process mode (default `1`) |
| `-c, --cooldown <MS>`                      | Sleep before each execution, in milliseconds (default `0`)                                     |
| `--niceness <NICE>`                        | Process niceness, `-20` (highest priority) to `19` (lowest)                                    |
| `--affinity <CPU,...>`                     | Pin the benchmark to these CPUs; per-CPU metrics cover only them                               |
| `--sockets <all\|ID,...>`                  | Sockets whose package metrics are observed (see [Placement](#placement))                       |
| `--rapl`, `--cycles`, `--misses`, `--cstates` | Enable [performance metric bundles](#available-performance-metric-bundles)                  |
| `--no-warnings`                            | Do not log warnings (build output, program stderr, topology); errors are still logged          |

Reading hardware counters requires sufficient permissions (root or `CAP_PERFMON`).

## Placement

- `--affinity` pins the benchmark to the given CPUs. Per-CPU metrics (`--cycles`, `--misses` and the core part of `--cstates`) are collected only on those CPUs.
- `--sockets` selects the sockets whose package metrics (`--rapl` and the package part of `--cstates`) are collected. Without `--affinity`, the benchmark is also pinned to all CPUs of those sockets. With both, the affinity CPUs must lie inside the selected sockets.
- The socket topology is detected from sysfs. Per-CPU samples are summed within their socket, and `time` is copied to every socket row of a measurement.
- `sockets:` can also be set in a scenario file (`all` or a list) or on a test. Precedence: test > scenario > `--sockets`.

```sh
green-languages a.yml --sockets 0 --affinity 0,1 --rapl --cycles
green-languages a.yml b.yml -o results --sockets all --rapl
```

## Available Performance Metric Bundles

> [!NOTE]
> Package metrics (RAPL, package C-states) are obtained per **socket**. Per-CPU metrics (cycles, misses, core C-states) are summed per socket over the observed CPUs.
> Metrics are only collected when their flag is enabled. Wall-clock time is always collected.

| Bundle      | Metric                           | Unit   |
| ----------- | -------------------------------- | ------ |
|             | Wall-Clock Time (Always Enabled) | Micros |
| `--rapl`    | RAPL Energy Domains              | Joules |
| `--cycles`  | CPU Cycles                       | Count  |
| `--misses`  | L1D, L1I, LLC, Branch Misses     | Count  |
| `--cstates` | CPU Low Power C-States           | Micros |

## Scenarios

**Check some [examples](examples).**

**Check the complete set of scenarios [green-languages-scenarios](https://github.com/PLEnergyDev/green-languages-scenarios).**

A scenario is a **YAML file** holding data to execute a program written in a programming language.

A basic example of a scenario written in C is shown. Per default, it measures the performance metrics of the whole process.

```yml
name: fibonacci
language: c
code: |
    #include <stdio.h>

    int fib(int n) {
        if (n <= 1) return n;
        return fib(n - 1) + fib(n - 2);
    }

    int main() {
        int result = fib(35);
        printf("%d\n", result);
        return 0;
    }
```

To measure a code segment in `C`, use `measure_start()` and `measure_end()` from `green.h` and enable `libgreen: true`.

The `libgreen: true` mapping enables the `internal` mode. In this mode, your executed benchmark receives `<internal_runs>` as an appended command-line argument (after any scenario `arguments`). The selected metrics, sockets and CPUs are passed to libgreen through the `LG_METRICS`, `LG_OUTPUT`, `LG_SOCKETS` and `LG_CPUS` environment variables, so `measure_start()` takes no arguments.

Call `measure_start()` and `measure_stop(context)`:

```yml
name: fibonacci
language: c
libgreen: true
code: |
    #include <stdio.h>
    #include <stdlib.h>
    #include <green.h>

    int fib(int n) {
        if (n <= 1) return n;
        return fib(n - 1) + fib(n - 2);
    }

    int main(int argc, char **argv) {
        if (argc < 2) {
            fprintf(stderr, "Usage: %s <internal_runs>\n", argv[0]);
            return 1;
        }
        int internal_runs = atoi(argv[1]);

        void *context = measure_start();
        int result = fib(35);
        printf("%d\n", result);
        measure_stop(context);

        return 0;
    }
```

To measure a code segment multiple times in `C` use `-i, --internal-runs` with an internal loop. This will measure `fib(35)` multiple times within the same process. 

```yml
name: fibonacci
language: c
libgreen: true
code: |
    #include <stdio.h>
    #include <stdlib.h>
    #include <green.h>

    int fib(int n) {
        if (n <= 1) return n;
        return fib(n - 1) + fib(n - 2);
    }

    int main(int argc, char **argv) {
        if (argc < 2) {
            fprintf(stderr, "Usage: %s <internal_runs>\n", argv[0]);
            return 1;
        }
        int internal_runs = atoi(argv[1]);

        for (int i = 0; i < internal_runs; i++)
        {
            void *context = measure_start();
            int result = fib(35);
            printf("%d\n", result);
            measure_stop(context);
        }

        return 0;
    }
```

## Supported Languages

### C/C++

```c
#include <stdlib.h>
#include <green.h>

int main(int argc, char **argv) {
    int internal_runs = atoi(argv[1]);

    for (int i = 0; i < internal_runs; i++)
    {
        void *context = measure_start();
        // Code segment to measure
        measure_stop(context);
    }
}
```

### Java

```java
class Green {
    static { System.loadLibrary("green"); }
    public native long measureStart();
    public native void measureStop(long context);
}

public static void main(final String[] args) {
    int internal_runs = Integer.parseInt(args[0]);

    Green green = new Green();

    for (int i = 0; i < internal_runs; i++) {
        long context = green.measureStart();
        // Code segment to measure
        green.measureStop(context);
    }
}
```

### C#

```c#
using System.Runtime.InteropServices;

class Program {
    [DllImport("libgreen", EntryPoint = "measure_start")]
    public static extern IntPtr measure_start();

    [DllImport("libgreen", EntryPoint = "measure_stop")]
    public static extern void measure_stop(IntPtr context);

    public static void Main(string[] args) {
        int internal_runs = int.Parse(args[0]);

        for (int i = 0; i < internal_runs; i++) {
            IntPtr context = measure_start();
            // Code segment to measure
            measure_stop(context);
        }
    }
}
```

### Rust

```rust
    use std::ffi::CString;

    #[link(name = "green")]
    unsafe extern "C" {
        fn measure_start() -> *mut std::ffi::c_void;
        fn measure_stop(context: *mut std::ffi::c_void);
    }

    fn main() {
        let internal_runs: usize = args[0].parse().expect("Invalid integer");

        for _ in 0..internal_runs {
            let context = unsafe { measure_start() };
            // Code segment to measure
            unsafe { measure_stop(context) };
        }
    }
```

### Ruby

```ruby
# Coming soon
```

### Python

```python
# Coming soon
```

## Tests

To define multiple tests within for same scenario, enumerate the tests at the end of the file using `---` as delimiter.

The example also shows how to pass compile time arguments and how to verify that the program output is correct.

> [!IMPORTANT]
> A current limitation is that `expected_stdout` must be in `base64` format:

```yml
name: fibonacci
language: c
libgreen: true
code: |
    #include <stdio.h>
    #include <stdlib.h>
    #include <green.h>

    int fib(int n) {
        if (n <= 1) return n;
        return fib(n - 1) + fib(n - 2);
    }

    int main(int argc, char **argv) {
        if (argc < 3) {
            fprintf(stderr, "Usage: %s <n> <internal_runs>\n", argv[0]);
            return 1;
        }

        int n = atoi(argv[1]);
        int internal_runs = atoi(argv[2]);

        for (int i = 0; i < internal_runs; i++)
        {
            void *context = measure_start();
            int result = fib(n);
            printf("%d\n", result);
            measure_stop(context);
        }

        return 0;
    }
compile_options: [-O3, -march=native]
---
name: optimized 30
arguments: [30]
expected_stdout: !!binary |
    ODMyMDQwCg==
---
name: optimized 35
arguments: [35]
expected_stdout: !!binary |
    OTIyNzQ2NQo=
---
name: unoptimized 40
arguments: [40]
compile_options: []
expected_stdout: !!binary |
    MTAyMzM0MTU1Cg==
```

## All Scenario Mappings

| Field           | Type   | Required | Description                                                                                 |
| --------------- | ------ | -------- | ------------------------------------------------------------------------------------------- |
| name            | String | Yes      | Scenario identifier used in output and logs. Test-level defines the test name               |
| language        | String | Yes      | Language: `c`, `cpp`, `cs`, `java`, `rust`                                      |
| code            | String | Yes      | Source code to compile and execute                                                          |
| description     | String | No       | Human-readable scenario description                                                         |
| compile_options | List   | No       | Compiler flags for compiled languages. Test-level overrides scenario-level                  |
| runtime_options | List   | No       | Runtime interpreter flags for non-compiled languages. Test-level overrides scenario-level   |
| arguments       | List   | No       | Program arguments. Test-level overrides scenario-level. Supports strings, numbers, booleans |
| framework       | String | No       | Required for C#: target framework (e.g.,net8.0)                                             |
| dependencies    | List   | No       | External package dependencies with name and optional version                                |
| libgreen        | Bool   | No       | `true` enables internal mode: only code between `measure_start()` and `measure_stop()` is measured |
| sockets         | String or List | No | `all` or a list of socket ids for package metrics. Precedence: test > scenario > `--sockets` |
| settings        | Map    | No       | Language-specific settings (e.g. Rust `edition`). Test-level overrides scenario-level       |
| stdin           | Binary | No       | Base64-encoded input piped to program. Test-level overrides scenario-level                  |
| expected_stdout | Binary | No       | Base64-encoded expected output for verification. Test-level overrides scenario-level        |


#!/usr/bin/env python3
"""Summarize Windows terminal trials without treating missing samples as zero."""
import argparse
from collections import defaultdict
import csv
from pathlib import Path
import statistics

from windows import TERMINALS

LABELS = {
    "voyager7": "Voyager7 25df8c8",
    "conhost": "Inbox conhost",
    "conemu": "ConEmu 230724",
    "wt": "Windows Terminal 1.25.2733.0 portable",
    "alacritty": "Alacritty 0.17.0 portable",
    "wezterm": "WezTerm 20240203-110809-5046fc22",
}


def format_samples(values, digits=1):
    if not values:
        return "—"
    med = statistics.median(values)
    return f"{med:.{digits}f} [{min(values):.{digits}f}–{max(values):.{digits}f}]"


def read_trial(path):
    result = {"proc": defaultdict(dict), "metric": {}}
    with path.open(errors="replace") as file:
        for row in csv.reader(file):
            if len(row) >= 7 and row[0] == "proc":
                _, stage, pid, name, private, working, cpu = row[:7]
                result["proc"][stage][int(pid)] = (name, int(private), int(working), float(cpu))
            elif len(row) == 3 and row[0] == "metric":
                result["metric"][row[1]] = float(row[2])
            elif row and row[0] == "status":
                result["status"] = int(row[1])
    return result


def metrics(trials, key, divisor=1):
    return format_samples([trial["metric"][key] / divisor for trial in trials if key in trial["metric"]])


def memory(trials, stage):
    private, working = [], []
    for trial in trials:
        processes = trial["proc"].get(stage, {})
        if processes:
            private.append(sum(proc[1] for proc in processes.values()) / 2**20)
            working.append(sum(proc[2] for proc in processes.values()) / 2**20)
    if not private:
        return "—"
    return f"{format_samples(private)} / {format_samples(working)}"


def write_report(directory, output):
    for domain, terminals in TERMINALS.items():
        output.write(f"## {domain}\n\n")
        output.write("| Terminal | Complete trials | Startup rendered / console ms |"
                     " Burst rendered / console s | Idle CPU ms/5s | Burst CPU ms |"
                     " Idle private / WS MiB | 5 tabs | 10 tabs | Two panes | After tab closure |"
                     " After emitting 100k | After burst |\n")
        output.write("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|\n")
        for terminal in terminals:
            samples = [read_trial(path) for path in sorted((directory / domain).glob(f"{terminal}-[0-9]*/result.csv"))]
            layouts = {}
            for group, stage in ((2, "split2"), (5, "tabs5"), (10, "tabs10")):
                paths = sorted((directory / domain).glob(f"{terminal}-group{group}-[0-9]*/result.csv"))
                layouts[stage] = [read_trial(path) for path in paths]
            layouts["split2"].extend(
                read_trial(path) for path in sorted((directory / domain).glob(f"{terminal}-layout-[0-9]*/result.csv"))
            )
            parts = [
                LABELS[terminal], f'{sum(row.get("status") == 0 for row in samples)}/{len(samples)}',
                f'{metrics(samples, "startup_present_ms")} / {metrics(samples, "startup_console_ms")}',
                f'{metrics(samples, "burst_present_ms", 1000)} / {metrics(samples, "burst_console_ms", 1000)}',
                metrics(samples, "idle_cpu_ms_over_5s"), metrics(samples, "burst_cpu_ms"),
                memory(samples, "idle"),
                *[memory(layouts[stage] or samples, stage) for stage in ("tabs5", "tabs10", "split2")],
                memory(layouts["tabs10"] or samples, "tabs_closed"),
                *[memory(samples, stage) for stage in ("history", "burst")],
            ]
            output.write("| " + " | ".join(parts) + " |\n")
        output.write("\n| Terminal | 10 MB ASCII rendered / console s | 10 MB cursor rendered / console s | Posted key to frame ms |\n")
        output.write("|---|---:|---:|---:|\n")
        for terminal in terminals:
            samples = [read_trial(path) for path in sorted((directory / domain).glob(f"{terminal}-[0-9]*/result.csv"))]
            sequence = " | ".join(f"{metrics(samples, name + '_present_ms', 1000)} / {metrics(samples, name + '_console_ms', 1000)}"
                                  for name in ("ascii", "cursor"))
            output.write(f"| {LABELS[terminal]} | {sequence} | {metrics(samples, 'input_to_frame_ms')} |\n")
        output.write("\n")


if __name__ == "__main__":
    import sys

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    write_report(parser.parse_args().directory, sys.stdout)

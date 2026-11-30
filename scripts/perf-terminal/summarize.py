#!/usr/bin/env python3
"""Summarize Windows terminal trials without treating missing samples as zero."""
import argparse
from collections import defaultdict
import csv
from pathlib import Path
import statistics

from windows import FAMILY_IMAGES, TERMINALS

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
    count = f" (n={len(values)})" if len(values) != 3 else ""
    return f"{med:.{digits}f} [{min(values):.{digits}f}–{max(values):.{digits}f}]{count}"


def read_trial(path, terminal):
    result = {"proc": defaultdict(dict), "metric": {}, "interaction": []}
    with path.open(errors="replace") as file:
        for row in csv.reader(file):
            if len(row) >= 7 and row[0] == "proc":
                _, stage, pid, name, private, working, cpu = row[:7]
                if name.lower() in FAMILY_IMAGES[terminal]:
                    result["proc"][stage][int(pid)] = (name, int(private), int(working), float(cpu))
            elif len(row) == 3 and row[0] == "metric":
                result["metric"][row[1]] = float(row[2])
            elif len(row) == 5 and row[:2] == ["interaction", "scroll_and_resize"]:
                result["interaction"] = row[2:4]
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


def trials_for(directory, label, terminal=None):
    terminal = terminal or label.split("-", 1)[0]
    return [read_trial(path, terminal) for path in sorted(directory.glob(f"{label}-[0-9]*/result.csv"))]


def interaction(trials, marker, needs_burst_marker=False):
    observed = [trial["interaction"] for trial in trials if trial["interaction"]
                and (not needs_burst_marker or "burst_present_ms" in trial["metric"])]
    return f"{sum(marker in flags for flags in observed)}/{len(observed)}" if observed else "—"


def write_report(directory, output):
    for domain, terminals in TERMINALS.items():
        cases = directory / domain
        output.write(f"## {domain}\n\n")
        output.write("| Terminal | Full sequence completed | Startup rendered / console ms |"
                     " Burst rendered / console s | Idle CPU ms/5s | Burst CPU ms |"
                     " Idle private / WS MiB | 5 tabs | 10 tabs | Two panes | After tab closure |"
                     " After emitting 100k | After burst |\n")
        output.write("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|\n")
        for terminal in terminals:
            samples = trials_for(cases, terminal)
            tab_only = trials_for(cases, f"{terminal}-tabs-only")
            baseline = tab_only or samples
            layouts = {}
            for group, stage in ((2, "split2"), (5, "tabs5"), (10, "tabs10")):
                layouts[stage] = trials_for(cases, f"{terminal}-group{group}")
            layouts["split2"].extend(trials_for(cases, f"{terminal}-layout"))
            parts = [
                LABELS[terminal],
                f'{sum(row.get("status") == 0 for row in samples)}/{len(samples)}' if samples else "—",
                f'{metrics(baseline, "startup_present_ms")} / {metrics(baseline, "startup_console_ms")}',
                f'{metrics(samples, "burst_present_ms", 1000)} / {metrics(samples, "burst_console_ms", 1000)}',
                metrics(baseline, "idle_cpu_ms_over_5s"), metrics(samples, "burst_cpu_ms"),
                memory(baseline, "idle"),
                *[memory(layouts[stage] or baseline, stage) for stage in ("tabs5", "tabs10", "split2")],
                memory(layouts["tabs10"] or baseline, "tabs_closed"),
                *[memory(samples, stage) for stage in ("history", "burst")],
            ]
            output.write("| " + " | ".join(parts) + " |\n")
        output.write("\n| Terminal | 10 MB ASCII rendered / console s | 10 MB cursor rendered / console s |"
                     " Posted key to frame ms | Scroll hid burst marker | Window width changed |\n")
        output.write("|---|---:|---:|---:|---:|---:|\n")
        for terminal in terminals:
            samples = trials_for(cases, terminal)
            sequence = " | ".join(f"{metrics(samples, name + '_present_ms', 1000)} / {metrics(samples, name + '_console_ms', 1000)}"
                                  for name in ("ascii", "cursor"))
            output.write(f"| {LABELS[terminal]} | {sequence} | {metrics(samples, 'input_to_frame_ms')} | "
                         f"{interaction(samples, 'marker_after_scroll=0', needs_burst_marker=True)} | "
                         f"{interaction(samples, 'width_changed=1')} |\n")
        output.write("\n")
        for profile, stage in (("history-only", "history"), ("burst-only", "burst"), ("ascii-only", "ascii")):
            rows = []
            for terminal in terminals:
                trials = trials_for(cases, f"{terminal}-{profile}")
                if trials:
                    rows.append((terminal, trials))
            if rows:
                output.write(f"### {profile} trials from a fresh one-tab window\n\n")
                output.write("| Terminal | Completed / attempted | Rendered / console s | CPU ms |"
                             " Private / WS after workload MiB |\n|---|---:|---:|---:|---:|\n")
                for terminal, trials in rows:
                    completed = sum(stage + "_console_ms" in row["metric"] for row in trials)
                    rendered = metrics(trials, stage + "_present_ms", 1000)
                    console = metrics(trials, stage + "_console_ms", 1000)
                    output.write(f"| {LABELS[terminal]} | {completed}/{len(trials)} | {rendered} / {console} | "
                                 f"{metrics(trials, stage + '_cpu_ms')} | "
                                 f"{memory(trials, stage)} |\n")
                output.write("\n")


def write_prototypes(directory, output):
    variants = (
        ("Win10 lazy readback", "win10", "readback-stock", "readback-lazy", ("idle", "split2")),
        ("Win7 scraper buffers (hook active)", "win7", "stock-hook-tabs", "scraper-small-hook-tabs",
         ("idle", "tabs5", "tabs10", "tabs_closed")),
        ("Win7 scraper buffers (scraper-only fallback)", "win7", "stock-tabs", "scraper-small-tabs",
         ("idle", "tabs5", "tabs10", "tabs_closed")),
    )
    rows = []
    for variant, domain, stock, candidate, stages in variants:
        cases = directory / domain
        stock_trials = trials_for(cases, stock, "voyager7")
        candidate_trials = trials_for(cases, candidate, "voyager7")
        if not stock_trials or not candidate_trials:
            continue
        for stage in stages:
            savings = []
            for before, after in zip(stock_trials, candidate_trials):
                if stage in before["proc"] and stage in after["proc"]:
                    stock_bytes = sum(proc[1] for proc in before["proc"][stage].values())
                    candidate_bytes = sum(proc[1] for proc in after["proc"][stage].values())
                    savings.append((stock_bytes - candidate_bytes) / 2**20)
            rows.append((variant, stage, memory(stock_trials, stage), memory(candidate_trials, stage),
                         format_samples(savings, 2)))
    if rows:
        output.write("## Prototype A/B\n\n")
        output.write("| Variant | Stage | Stock private / WS MiB | Candidate private / WS MiB |"
                     " Paired private saving MiB |\n|---|---|---:|---:|---:|\n")
        for row in rows:
            output.write("| " + " | ".join(row) + " |\n")


if __name__ == "__main__":
    import sys

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    directory = parser.parse_args().directory
    write_report(directory, sys.stdout)
    write_prototypes(directory, sys.stdout)

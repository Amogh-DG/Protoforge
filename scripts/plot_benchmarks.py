import csv
from collections import defaultdict
from pathlib import Path
import matplotlib.pyplot as plt

CSV_PATH = Path("experiments/results/results.csv")
OUT_DIR = Path("experiments/graphs")
OUT_DIR.mkdir(parents=True, exist_ok=True)

plt.rcParams.update({
    "figure.facecolor": "#0C0D0B",
    "axes.facecolor": "#131411",
    "axes.edgecolor": "#23241F",
    "axes.labelcolor": "#D6D2C4",
    "text.color": "#D6D2C4",
    "xtick.color": "#8F8C80",
    "ytick.color": "#8F8C80",
    "grid.color": "#23241F",
    "grid.linestyle": "--",
    "grid.linewidth": 0.6,
    "font.family": "monospace",
})

COLORS = {
    "Stop-and-Wait": "#B48EAD",
    "Go-Back-N": "#E8C547",
    "Selective Repeat": "#86B7D4",
    "SR + Reno CC": "#9BCF86",
}

with CSV_PATH.open() as f:
    rows = list(csv.DictReader(f))


def mean_by(suite, x_key, y_key):
    buckets = defaultdict(list)
    for r in rows:
        if r["suite"] == suite and r["success"] == "true":
            buckets[(r["protocol_label"], float(r[x_key]))].append(float(r[y_key]))
    series = defaultdict(list)
    for (proto, x), vals in sorted(buckets.items(), key=lambda kv: kv[0][1]):
        series[proto].append((x, sum(vals) / len(vals)))
    return series


def plot_series(series, xlabel, ylabel, title, filename):
    fig, ax = plt.subplots(figsize=(8, 4.5), dpi=150)
    for proto, pts in series.items():
        xs = [p[0] for p in pts]
        ys = [p[1] for p in pts]
        ax.plot(xs, ys, marker="s", linewidth=2.0, label=proto, color=COLORS.get(proto, "#FF7A2F"))
    ax.set_xlabel(xlabel)
    ax.set_ylabel(ylabel)
    ax.set_title(title, color="#FF7A2F", pad=10)
    ax.grid(True)
    ax.legend(facecolor="#131411", edgecolor="#23241F")
    fig.tight_layout()
    fig.savefig(OUT_DIR / filename)
    plt.close(fig)


plot_series(
    mean_by("loss_sweep", "loss_pct", "goodput_kbps"),
    "Forward Packet Loss (%)",
    "Application Goodput (kbit/s)",
    "ProtoForge: Goodput vs Packet Loss (RTT ~62 ms, N=12)",
    "loss_vs_goodput.png",
)

plot_series(
    mean_by("loss_sweep", "loss_pct", "retx_ratio_pct"),
    "Forward Packet Loss (%)",
    "Retransmission Ratio (%)",
    "ProtoForge: Retransmission Overhead vs Packet Loss",
    "loss_vs_retx.png",
)

plot_series(
    mean_by("latency_sweep", "latency_ms", "goodput_kbps"),
    "One-Way Latency (ms)",
    "Application Goodput (kbit/s)",
    "ProtoForge: Impact of Latency on Stop-and-Wait vs Windowed ARQ",
    "latency_vs_goodput.png",
)

plot_series(
    mean_by("window_sweep", "window_size", "goodput_kbps"),
    "Sliding Window Size N (packets)",
    "Application Goodput (kbit/s)",
    "ProtoForge: Window Size Scaling (2% Loss, 30 ms One-Way Latency)",
    "window_vs_goodput.png",
)

print("Generated 4 graphs in", OUT_DIR)

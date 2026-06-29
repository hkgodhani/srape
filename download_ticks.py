import requests
import pandas as pd
import zipfile
import io
from datetime import datetime
import os
import gc
import sys
from pathlib import Path
import time


def download_exness_tick(symbol='XAUUSDm', year=2024, month=1, output_base=None):
    month_str = str(month).zfill(2)

    if output_base is None:
        output_base = Path(f"../{symbol}")
    else:
        output_base = Path(output_base)
    output_dir = output_base / str(year) / month_str
    output_dir.mkdir(parents=True, exist_ok=True)

    output_file = output_dir / f"Exness_{symbol}_{year}_{month_str}.parquet"

    if output_file.exists():
        file_size = output_file.stat().st_size / 1024 / 1024
        print(f"  Skip: {output_file.name} ({file_size:.2f} MB) - already exists")
        return str(output_file), True

    url = f"https://ticks.ex2archive.com/ticks/{symbol}/{year}/{month_str}/Exness_{symbol}_{year}_{month_str}.zip"

    try:
        response = requests.get(url, timeout=300, stream=True)

        if response.status_code == 404:
            print(f"  Data not available (404) - Skipping...")
            return None, False
        elif response.status_code != 200:
            print(f"  Download failed: HTTP {response.status_code}")
            return None, False

        file_size = int(response.headers.get('content-length', 0)) / 1024 / 1024

        with zipfile.ZipFile(io.BytesIO(response.content)) as z:
            csv_files = [f for f in z.namelist() if f.endswith('.csv')]
            if not csv_files:
                print(f"  No CSV found in ZIP")
                return None, False
            csv_file = csv_files[0]
            with z.open(csv_file) as f:
                df = pd.read_csv(f, names=['time', 'bid', 'ask'], header=0)

        print(f"  ZIP: {file_size:.2f} MB → {len(df):,} ticks", end="")

        df['time'] = pd.to_datetime(df['time'], format='ISO8601', utc=True)
        df.sort_values('time', inplace=True)
        df.drop_duplicates(subset=['time'], inplace=True)
        df['ask'] = df['ask'].astype(float)
        df['bid'] = df['bid'].astype(float)
        df.reset_index(drop=True, inplace=True)

        df.to_parquet(output_file, engine='pyarrow', compression='snappy', index=False)

        parquet_size = os.path.getsize(output_file) / 1024 / 1024
        ratio = (file_size / parquet_size) if parquet_size > 0 else 0

        print(f", Parquet: {parquet_size:.2f} MB ({ratio:.1f}x), {df['time'].min().strftime('%Y-%m-%d')} → {df['time'].max().strftime('%Y-%m-%d')}, ${df['bid'].min():.2f}–${df['bid'].max():.2f}")

        return str(output_file), True

    except requests.exceptions.Timeout:
        print(f"  Timeout")
        return None, False
    except requests.exceptions.RequestException as e:
        print(f"  Network error: {e}")
        return None, False
    except Exception as e:
        print(f"  Error: {e}")
        return None, False


def download_range(symbol='XAUUSDm', start_year=2015, start_month=8, end_year=2026, end_month=5, output_base=None):
    print("=" * 70)
    print(f"  DOWNLOADING: {symbol}")
    print(f"  Range: {start_year}-{start_month:02d} → {end_year}-{end_month:02d}")
    print("=" * 70)

    if output_base is None:
        output_base = Path(f"../{symbol}")
    else:
        output_base = Path(output_base)

    stats = {'successful': 0, 'failed': 0, 'skipped': 0, 'total_size_mb': 0, 'start_time': datetime.now()}

    months = []
    for year in range(start_year, end_year + 1):
        start_m = start_month if year == start_year else 1
        end_m = end_month if year == end_year else 12
        for month in range(start_m, end_m + 1):
            months.append((year, month))

    print(f"  Total months: {len(months)}")
    print(f"  Output: {output_base.absolute()}")
    print(f"  Started: {stats['start_time'].strftime('%Y-%m-%d %H:%M:%S')}\n")

    for idx, (year, month) in enumerate(months, 1):
        month_str = f"{month:02d}"
        pct = idx / len(months) * 100
        print(f"[{idx}/{len(months)} ({pct:.1f}%)] {year}-{month_str}  ", end="")

        result, is_new = download_exness_tick(symbol, year, month, output_base)

        if result:
            if is_new:
                stats['successful'] += 1
            else:
                stats['skipped'] += 1
            stats['total_size_mb'] += Path(result).stat().st_size / 1024 / 1024
        else:
            stats['failed'] += 1
            print()

        gc.collect()

        if idx < len(months):
            time.sleep(0.5)

    elapsed = datetime.now() - stats['start_time']

    print("\n" + "=" * 70)
    print("  DOWNLOAD COMPLETE!")
    print("=" * 70)
    print(f"  New:        {stats['successful']}")
    print(f"  Skipped:    {stats['skipped']}")
    print(f"  Failed:     {stats['failed']}")
    print(f"  Total size: {stats['total_size_mb']:.0f} MB ({stats['total_size_mb']/1024:.2f} GB)")
    print(f"  Elapsed:    {elapsed}")
    print(f"  Location:   {output_base.absolute()}")
    print("=" * 70)


if __name__ == "__main__":
    download_range(
        symbol='XAUUSDm',
        start_year=2015,
        start_month=8,
        end_year=2026,
        end_month=5,
        output_base=Path('/root/srape/data/ticks')
    )

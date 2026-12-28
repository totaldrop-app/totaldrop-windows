// SPDX-FileCopyrightText: 2026 The TotalDrop Contributors
// SPDX-License-Identifier: GPL-3.0-or-later

namespace TotalDrop.WinUI.Services;

/// <summary>
/// A contiguous horizontal run of dark QR modules on row <see cref="Y"/>.
/// </summary>
public readonly record struct QrRun(int X, int Y, int Width);

/// <summary>
/// Pure, reflection-free validator and horizontal run-length encoder for QR
/// module matrices produced by Rust (<c>totaldrop_win_code_qr_json</c>).
/// </summary>
public static class QrPathPlanner
{
    public const int MinSide = 21;
    public const int MaxSide = 177;
    public const double SideBySideMinPageWidth = 520.0;
    public const double SideBySideMaxTextScale = 1.25;

    /// <summary>
    /// Returns <see langword="true"/> only when the Send screen is strictly in
    /// the waiting phase and holds a non-empty QR matrix with valid dimensions.
    /// </summary>
    public static bool ShouldDisplayForWaitingPhase(bool isWaitingPhase, int side, string? modules) =>
        isWaitingPhase
        && side >= MinSide
        && side <= MaxSide
        && !string.IsNullOrEmpty(modules)
        && modules.Length == side * side;

    /// <summary>
    /// Decides whether the QR panel sits beside the transfer code or stacks
    /// below it so narrow windows and elevated text scales never crowd copy/QR.
    /// </summary>
    public static bool ShouldLayoutSideBySide(double pageWidth, double textScaleFactor) =>
        double.IsFinite(pageWidth)
        && double.IsFinite(textScaleFactor)
        && pageWidth >= SideBySideMinPageWidth
        && textScaleFactor > 0.0
        && textScaleFactor <= SideBySideMaxTextScale;

    /// <summary>
    /// Validates <paramref name="side"/> and row-major <paramref name="modules"/>
    /// (<c>'1'</c> dark, <c>'0'</c> light) and collapses adjacent dark modules on
    /// each row into horizontal runs for compact vector rendering.
    /// </summary>
    public static bool TryBuildRuns(int side, string? modules, out IReadOnlyList<QrRun> runs)
    {
        runs = [];
        if (side < MinSide || side > MaxSide || string.IsNullOrEmpty(modules))
        {
            return false;
        }

        int expectedLen;
        try
        {
            expectedLen = checked(side * side);
        }
        catch (OverflowException)
        {
            return false;
        }

        if (modules.Length != expectedLen)
        {
            return false;
        }

        List<QrRun> result = [];
        for (int y = 0; y < side; y++)
        {
            int rowOffset = y * side;
            int runStart = -1;
            for (int x = 0; x < side; x++)
            {
                char ch = modules[rowOffset + x];
                if (ch == '1')
                {
                    if (runStart < 0)
                    {
                        runStart = x;
                    }
                }
                else if (ch == '0')
                {
                    if (runStart >= 0)
                    {
                        result.Add(new QrRun(runStart, y, x - runStart));
                        runStart = -1;
                    }
                }
                else
                {
                    return false;
                }
            }

            if (runStart >= 0)
            {
                result.Add(new QrRun(runStart, y, side - runStart));
            }
        }

        runs = result;
        return true;
    }
}

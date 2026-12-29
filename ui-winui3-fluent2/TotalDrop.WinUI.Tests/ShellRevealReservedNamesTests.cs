// SPDX-FileCopyrightText: 2026 The TotalDrop Contributors
// SPDX-License-Identifier: GPL-3.0-or-later

using TotalDrop.WinUI.Services;
using Xunit;

namespace TotalDrop.WinUI.Tests;

public sealed class ShellRevealReservedNamesTests
{
    [Theory]
    [InlineData("CONIN$")]
    [InlineData("conin$")]
    [InlineData("CONIN$.txt")]
    [InlineData("conin$ .txt")]
    [InlineData("CONOUT$")]
    [InlineData("conout$.log")]
    [InlineData("CLOCK$")]
    [InlineData("clock$.bin")]
    [InlineData("COM\u00B9")]
    [InlineData("COM\u00B2.txt")]
    [InlineData("COM\u00B3")]
    [InlineData("LPT\u00B9")]
    [InlineData("LPT\u00B2.dat")]
    [InlineData("LPT\u00B3")]
    [InlineData("CON.tar.gz")]
    [InlineData("report.txt.")]
    [InlineData("report.txt ")]
    [InlineData("a\u061Cb.txt")]
    [InlineData("a\u200Eb.txt")]
    [InlineData("a\u200Fb.txt")]
    [InlineData("invoice\u202Efdp.exe")]
    [InlineData("a\u2066b.txt")]
    [InlineData("a\u2067b.txt")]
    [InlineData("a\u2068b.txt")]
    [InlineData("a\u2069b.txt")]
    [InlineData("a\u200Bb.txt")]
    [InlineData("a\u2060b.txt")]
    [InlineData("a\uFEFFb.txt")]
    [InlineData("a\u2028b.txt")]
    [InlineData("a\u2029b.txt")]
    public void IsValidSegment_RejectsReservedNamesTrailingPunctuationAndBidiMarks(string segment)
    {
        string escaped = string.Concat(segment.EnumerateRunes().Select(r =>
            r.Value is >= 0x20 and <= 0x7E ? r.ToString() : $"<U+{r.Value:X4}>"));
        Assert.False(ShellRevealPlanner.IsValidSegment(segment), $"Expected segment '{escaped}' to be rejected.");
    }

    [Theory]
    [InlineData("\u0641\u0627\u06CC\u0644\u200C\u0647\u0627.pdf")]
    [InlineData("family_\uD83D\uDC68\u200D\uD83D\uDC69\u200D\uD83D\uDC67.png")]
    [InlineData("\u845B\uDB40\uDD00\u57CE.txt")]
    public void IsValidSegment_AllowsPersianZwnjZwjEmojiAndCjkIvs(string segment)
    {
        Assert.True(ShellRevealPlanner.IsValidSegment(segment));
        string prefix = OperatingSystem.IsWindows() ? @"C:\Downloads\" : "/tmp/downloads/";
        Assert.True(ShellRevealPlanner.CanRevealItemPath(prefix + segment));
    }

    [Theory]
    [InlineData("CONIN$.txt", true)]
    [InlineData("CONOUT$", true)]
    [InlineData("CLOCK$.dat", true)]
    [InlineData("conin$ .log", true)]
    [InlineData("COM\u00B9.txt", true)]
    [InlineData("LPT\u00B3.txt", true)]
    [InlineData("console_notes.txt", false)]
    [InlineData("clockwork.bin", false)]
    public void IsReservedDosSegment_MatchesCanonicalWindowsDevices(string segment, bool expected)
    {
        Assert.Equal(expected, ShellRevealPlanner.IsReservedDosSegment(segment));
    }

    [Fact]
    public void CanRevealItemPath_RejectsBidiMarksAndNewReservedDevices()
    {
        string prefix = OperatingSystem.IsWindows() ? @"C:\Downloads\" : "/tmp/downloads/";
        foreach (string name in new[] { "CONIN$", "CONOUT$.txt", "CLOCK$", "invoice\u202Efdp.exe", "a\u061Cb.txt", "a\u200Eb.txt", "a\u200Fb.txt", "a\uFDD0b.txt", "a\uDB40\uDC01b.txt" })
        {
            Assert.False(ShellRevealPlanner.CanRevealItemPath(prefix + name));
        }

        Assert.True(ShellRevealPlanner.CanRevealItemPath(prefix + "clockwork-report.pdf"));
    }
}

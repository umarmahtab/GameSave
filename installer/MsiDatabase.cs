using System;
using System.IO;
using System.Runtime.InteropServices;

public static class MsiDatabase
{
    [DllImport("msi.dll", CharSet = CharSet.Unicode)]
    private static extern uint MsiOpenDatabase(string path, IntPtr mode, out uint database);
    [DllImport("msi.dll", CharSet = CharSet.Unicode)]
    private static extern uint MsiDatabaseOpenView(uint database, string query, out uint view);
    [DllImport("msi.dll")]
    private static extern uint MsiViewExecute(uint view, uint record);
    [DllImport("msi.dll")]
    private static extern uint MsiCreateRecord(uint fields);
    [DllImport("msi.dll", CharSet = CharSet.Unicode)]
    private static extern uint MsiRecordSetString(uint record, uint field, string value);
    [DllImport("msi.dll")]
    private static extern uint MsiRecordSetInteger(uint record, uint field, int value);
    [DllImport("msi.dll", CharSet = CharSet.Unicode)]
    private static extern uint MsiRecordSetStream(uint record, uint field, string file);
    [DllImport("msi.dll", CharSet = CharSet.Unicode)]
    private static extern uint MsiGetSummaryInformation(uint database, string path, uint capacity, out uint summary);
    [DllImport("msi.dll", CharSet = CharSet.Unicode)]
    private static extern uint MsiSummaryInfoSetProperty(uint summary, uint field, uint type, int number, IntPtr fileTime, string value);
    [DllImport("msi.dll")]
    public static extern uint MsiSummaryInfoPersist(uint summary);
    [DllImport("msi.dll")]
    public static extern uint MsiDatabaseCommit(uint database);
    [DllImport("msi.dll")]
    public static extern uint MsiCloseHandle(uint handle);

    public static void Check(uint result, string operation)
    {
        if (result != 0) throw new InvalidOperationException(operation + " (MSI error " + result + ")");
    }

    public static uint Create(string path)
    {
        uint database;
        Check(MsiOpenDatabase(path, new IntPtr(3), out database), "Creating database");
        return database;
    }

    public static uint Summary(uint database)
    {
        uint summary;
        Check(MsiGetSummaryInformation(database, null, 12, out summary), "Opening summary");
        return summary;
    }

    public static void SetSummary(uint summary, uint field, object value)
    {
        var text = value as string;
        var type = text != null ? 30u : (field == 1 ? 2u : 3u);
        int number = text == null ? Convert.ToInt32(value) : 0;
        Check(MsiSummaryInfoSetProperty(summary, field, type, number, IntPtr.Zero, text), "Setting summary property " + field);
    }

    public static void Execute(uint database, string query, object[] values)
    {
        uint view;
        Check(MsiDatabaseOpenView(database, query, out view), query);
        uint record = 0;
        try
        {
            if (values != null)
            {
                record = MsiCreateRecord((uint)values.Length);
                if (record == 0) throw new InvalidOperationException("Creating MSI record");
                for (uint index = 0; index < values.Length; index++)
                {
                    var value = values[index];
                    if (value == null) continue;
                    var file = value as FileInfo;
                    var text = value as string;
                    uint result = file != null ? MsiRecordSetStream(record, index + 1, file.FullName) :
                        text != null ? MsiRecordSetString(record, index + 1, text) :
                        MsiRecordSetInteger(record, index + 1, Convert.ToInt32(value));
                    Check(result, "Setting MSI record field " + (index + 1));
                }
            }
            Check(MsiViewExecute(view, record), query);
        }
        finally
        {
            if (record != 0) MsiCloseHandle(record);
            MsiCloseHandle(view);
        }
    }
}

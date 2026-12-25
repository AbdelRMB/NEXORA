databases-about = Tables, queries and rows
databases-empty = No database yet
databases-emptyHint = Add a SQLite file, or a PostgreSQL or MySQL server.
databases-new = Add a database
databases-edit = Change this connection
databases-forget = Forget this connection
databases-forgetTitle = Forget { $name }?
databases-forgetKept = The database itself is left alone. NEXORA forgets its address and its password.
databases-connection = Database
databases-tables = Tables
databases-noTable = No table
databases-view = view
databases-showColumns = Show the columns
databases-foldColumns = Hide the columns
databases-readAgain = Read the tables again
databases-query = Query
databases-queryHint = Choose a table, or write a query. Ctrl+Enter runs it.
databases-run = Run
databases-notRun = The rows are shown here.
databases-rows = Rows
databases-noRow = No row
databases-onlyReads = Read only
databases-canChange = Can change the data
databases-newTitle = Add a database
databases-editTitle = Change the connection
databases-kind = Kind
databases-name = Name
databases-file = File
databases-browse = Browse…
databases-wrongFile = Choose an existing file.
databases-wrong = Fill in this field, or correct it.
databases-host = Server
databases-port = Port
databases-database = Database name
databases-databaseHint = Empty: the default one of the server.
databases-user = User
databases-password = Password
databases-passwordKept = Unchanged
databases-passwordAgain = Another server: type the password again.
databases-tls = Encrypt the connection (TLS) and check the certificate of the server
databases-writable = Allow queries that change the data
databases-test = Test
databases-works = The database answers.
databases-save = Save
databases-someRows = { $count ->
    [one] { $count } row in { $time }
   *[other] { $count } rows in { $time }
}
databases-firstRows = First { $count } rows in { $time }
databases-changed = { $count ->
    [one] { $count } row changed in { $time }
   *[other] { $count } rows changed in { $time }
}

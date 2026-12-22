import sqlite3,os
c=sqlite3.connect(os.path.expandvars(r'%APPDATA%\Bardo\bardo.db'),timeout=10)
c.execute("update job set state='running',progress=0,leased_by=null,leased_until=null where kind='backup'"); c.commit(); print('cut', c.total_changes)

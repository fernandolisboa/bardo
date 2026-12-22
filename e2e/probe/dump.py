import sqlite3,sys,os,time
db=os.path.expandvars(r'%APPDATA%\Bardo\bardo.db')
if not os.path.exists(db): sys.exit()
c=sqlite3.connect(f'file:{db}?mode=ro',uri=True,timeout=10)
now=int(time.time()*1000)
t=time.strftime('%H:%M:%S',time.gmtime())+f'.{now%1000:03}'
for k,s,a,l,u,up in c.execute("select kind,state,attempts,substr(leased_by,1,6),leased_until,updated_at from job"):
    print('DB',t,sys.argv[1],k,s,a,l,u and u-now,up[11:])
for r in c.execute("select substr(id,1,6),role,started_at,seen_at from job_runner"): print('DB   runner',r[0],r[1],r[2]-now,r[3]-now)

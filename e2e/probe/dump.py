import sqlite3,sys,os,json,time
db=os.path.expandvars(r'%APPDATA%\Bardo\bardo.db')
c=sqlite3.connect(f'file:{db}?mode=ro',uri=True,timeout=10)
now=int(time.time()*1000)
for r in c.execute("select id,kind,state,progress,attempts,failure_kind,failure_detail,leased_by,leased_until,updated_at,payload from job"):
    r=list(r); r[8]=None if r[8] is None else r[8]-now; print(sys.argv[1],json.dumps(r))
for r in c.execute("select id,role,started_at,seen_at from job_runner"): print(sys.argv[1],'runner',r[0],r[1],r[2]-now,r[3]-now)
print(sys.argv[1],'now',time.strftime('%H:%M:%S',time.gmtime()),now%1000)

#!/usr/bin/env python3
"""Which bundled icons have a resource in the provider (measured from `tofu providers schema -json`).

    python3 -I tools/tofu-schema/coverage.py aws.json azurerm.json google.json docs/opentofu

Writes docs/opentofu/icon-coverage.tsv. A match is by name (exact) or by name prefix (family),
with a few aliases; both need a person to confirm before an icon is added to a catalogue.
"""
import json,re,collections,csv
import sys,pathlib
SCHEMAS=dict(zip(('aws','azure','gcp'),sys.argv[1:4]))
OUT=pathlib.Path(sys.argv[4])
man=json.load(open('resources/icon-packs/generated/manifest.json'))['icons']
cur={c:set(i for r in json.load(open(f'resources/tofu/{c}.json'))['resources'] for i in r.get('icons',[])) for c in['aws','azure','gcp']}
def types(path):
    d=json.load(open(path));((s,sch),)=d['provider_schemas'].items();return sorted(sch['resource_schemas'])
R={c:types(p) for c,p in SCHEMAS.items()}
PFX={'aws':'aws_','azure':'azurerm_','gcp':'google_'}
STOP={'amazon','aws','azure','microsoft','google','cloud','gcp','the','for','and','of','with','classic'}
def words(name):
    name=re.sub(r'\(.*?\)','',name)
    return [w for w in re.findall(r'[A-Za-z0-9]+',name.lower()) if w not in STOP]
def keys(name):
    w=words(name)
    ks=set()
    j=''.join(w); ks.add(j); ks.add(j.replace('services','service').rstrip('s'))
    ks.add(''.join(x for x in w if x not in('service','services','elastic')))
    return {k for k in ks if len(k)>=3}
ALIAS={ # icon key -> resource-family key; each is checked against the provider schema below
 'aws':{'aurora':'rdscluster','documentdb':'docdb','datafirehose':'kinesisfirehose','elasticblockstore':'ebs','ebs':'ebs','ec2autoscaling':'autoscaling','autoscaling':'autoscaling','elasticloadbalancing':'lb','simplestorageservice':'s3','simplequeueservice':'sqs','simplenotificationservice':'sns','identityandaccessmanagement':'iam','keymanagementservice':'kms','relationaldatabaseservice':'db','cloudfront':'cloudfront','elasticcontainerregistry':'ecr','dynamodb':'dynamodb','virtualprivatecloud':'vpc','eventbridge':'cloudwatchevent','cloudwatch':'cloudwatch','stepfunctions':'sfn','secretsmanager':'secretsmanager'},
 'azure':{'appservice':'serviceplan','appserviceplans':'serviceplan','appservices':'linuxwebapp','functionapps':'linuxfunctionapp','virtualmachines':'linuxvirtualmachine','virtualnetworks':'virtualnetwork','kubernetesservices':'kubernetescluster','sqldatabases':'mssqldatabase','sqlservers':'mssqlserver','storageaccounts':'storageaccount','keyvaults':'keyvault','loadbalancers':'lb','applicationgateways':'applicationgateway','loganalyticsworkspaces':'loganalyticsworkspace','azurecosmosdb':'cosmosdbaccount','eventhubs':'eventhubnamespace','servicebus':'servicebusnamespace','containerregistries':'containerregistry','publicipaddresses':'publicip','networksecuritygroups':'networksecuritygroup','networkinterfaces':'networkinterface','azurefirewall':'firewall','dnszones':'dnszone','privatednszones':'privatednszone','applicationinsights':'applicationinsights','azuredatabaseforpostgresqlservers':'postgresqlflexibleserver','azuredatabaseformysqlservers':'mysqlflexibleserver','managedidentities':'userassignedidentity','azureredis':'redis','rediscaches':'rediscache'},
 'gcp':{'cloudrun':'cloudrunv2service','cloudstorage':'storagebucket','cloudsql':'sqldatabaseinstance','computeengine':'computeinstance','kubernetesengine':'containercluster','cloudfunctions':'cloudfunctions2function','pubsub':'pubsubtopic','bigquery':'bigquerydataset','cloudkms':'kmskeyring','secretmanager':'secretmanagersecret','cloudspanner':'spannerinstance','cloudnat':'computerouternat','cloudrouter':'computerouter','cloudarmor':'computesecuritypolicy','cloudloadbalancing':'computeurlmap','cloudfirewallrules':'computefirewall','virtualprivatecloud':'computenetwork','cloudnetwork':'computesubnetwork','cloudexternalipaddresses':'computeaddress','cloudiam':'serviceaccount','identityandaccessmanagement':'serviceaccount','identityplatform':'identityplatformconfig','cloudbigtable':'bigtableinstance','cloudmemorystore':'redisinstance','cloudfirestore':'firestoredatabase','cloudeventarc':'eventarctrigger','cloudscheduler':'cloudschedulerjob'},
}
def rn(t,c):
    s=t[len(PFX[c]):]
    return re.sub(r'[^a-z0-9]','',s)
fam={c:[(t,rn(t,c)) for t in R[c]] for c in R}
rows=[]
for iid,meta in man.items():
    c=iid.split(':')[0]
    if c not in R: continue
    if meta.get('set') in('Category','Group'): continue
    ks=keys(meta['name']); al=ALIAS[c]
    cand=set(); how=''
    for k in list(ks):
        if k in al: ks.add(al[k])
    exact=sorted({t for t,r in fam[c] for k in ks if r==k})
    fa=sorted({t for t,r in fam[c] for k in ks if len(k)>=4 and r.startswith(k)} - set(exact))
    rows.append(dict(cloud=c,icon=iid,name=meta['name'],kind=meta.get('set',''),exact=exact,family=fa,now=iid in cur[c]))
tot=collections.Counter();ex=collections.Counter();fm=collections.Counter();now=collections.Counter()
for r in rows:
    tot[r['cloud']]+=1
    if r['exact']: ex[r['cloud']]+=1
    elif r['family']: fm[r['cloud']]+=1
    if r['now']: now[r['cloud']]+=1
print('provider resource types',{c:len(R[c]) for c in R})
print('icons considered',dict(tot));print('with exact resource',dict(ex));print('family only',dict(fm));print('supported now',dict(now))
with open(OUT / "icon-coverage.tsv", "w", encoding="utf-8") as f:
    f.write("# cloud\ticon\tname\tkind\tsupported_now\tmatch\tresource_types (exact, else up to 8 of the family)\n")
    for r in sorted(rows, key=lambda r: (r["cloud"], not r["now"], not r["exact"], not r["family"], r["name"])):
        m = "exact" if r["exact"] else "family" if r["family"] else "none"
        t = r["exact"] or r["family"][:8]
        now = "yes" if r["now"] else "no"
        f.write(f'{r["cloud"]}\t{r["icon"]}\t{r["name"]}\t{r["kind"]}\t{now}\t{m}\t{", ".join(t)}\n')

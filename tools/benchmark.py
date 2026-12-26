"""在 OpenRouter 上复测随问的中文短答。需安装 httpx。只发合成问题，产生费用。"""
import argparse
import getpass
import json
import os
from statistics import median
from time import monotonic

import httpx

ENDPOINT = 'https://openrouter.ai/api/v1/chat/completions'
FLASH = 'deepseek/deepseek-v4.1-flash'
MODELS = {
    'base': ('google/gemini-helium', None),
    'helium': ('google/gemini-helium', 'minimal'),
    'lite': ('google/gemini-3.1-flash-lite', 'none'),
    'cold': (FLASH, 'none'),
    'flash': (FLASH, 'none'),
}
qs=['为什么白天的天空是蓝色的？','给朋友写一句不俗套的生日祝福。','下班只有半小时，想吃热乎的，有什么简单的晚饭推荐？','人在电梯里为什么感觉自己会变重？','想称赞同事的报告做得好，怎么说比较真诚？','冰水杯外的水珠是从哪里来的？','如何在周末放松一下，又不花太多钱？','用大白话解释什么叫潮汐锁定。','怎么理解英文里的 make a difference？','我想培养拍照的习惯，有什么小建议？','为什么月亮总是同一面朝向地球？','一只猫第一次看到雪会怎么样？']


def payload(name, question):
    model, effort = MODELS[name]
    body = dict(model=model, stream=True, stream_options={'include_usage': True},
                max_tokens=4096 if 'helium' in model else 200,
                messages=[dict(role='user', content=question+' 用中文回答，控制在 60 到 90 字。')])
    if effort:
        body.update(reasoning={'effort': effort}, provider={
            'sort': 'latency', 'preferred_min_throughput': 150,
            'max_price': {'prompt': 3, 'completion': 15},
        })
    return body


def measure(client, key, body):
    start = monotonic()
    first = forty = last = cost = None
    chars = initial = 0
    with client.stream('POST', ENDPOINT, headers={'Authorization': 'Bearer '+key}, json=body) as resp:
        resp.raise_for_status()
        for line in resp.iter_lines():
            if not line.startswith('data:'):
                continue
            data = line[5:].strip()
            if not data or data == '[DONE]':
                continue
            msg = json.loads(data)
            if msg.get('error'):
                raise ValueError('接口返回错误，已停止')
            if msg.get('usage'):
                cost = msg['usage'].get('cost', cost)
            for part in msg.get('choices') or []:
                delta = part.get('delta') or {}
                n = len(''.join((delta.get('content') or '').split()))
                if not n:
                    continue
                last = round(1000*(monotonic()-start))
                chars += n
                if first is None:
                    first, initial = last, n
                if chars >= 40 and forty is None:
                    forty = last
    if cost is None or first is None:
        raise ValueError('未收到计费数据或正文，已停止')
    cps = 1000*(chars-initial)/(last-first) if last-first >= 10 else None
    return dict(first=first, forty=forty, cps=cps, cost=cost)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--group', choices=['connection','models'], default='connection')
    parser.add_argument('--rounds', type=int, default=3)
    args = parser.parse_args()
    if not 1 <= args.rounds <= 12:
        parser.error('每组可测 1 至 12 轮')
    names = ['base','helium','flash','lite'] if args.group == 'models' else ['cold','flash']
    print('本次将调用付费接口，最多', len(names)*args.rounds, '次。不会读取随问配置。')
    key = (os.getenv('OPENROUTER_API_KEY') or getpass.getpass('OpenRouter API Key  ')).strip()
    if not key or not key.isascii() or any(c.isspace() for c in key):
        parser.error('请检查密钥')
    cost = 0.0
    rows = {n: [] for n in names}
    with httpx.Client(timeout=35, follow_redirects=False, limits=httpx.Limits(keepalive_expiry=60)) as pool:
        for i in range(1, args.rounds+1):
            index = i if args.group == 'models' else i+6
            k = index % len(names)
            for n in names[k:]+names[:k]:
                if cost >= 0.40:
                    raise SystemExit('本轮累计回执已达到 0.40 美元，停止继续调用')
                body = payload(n, qs[index % len(qs)])
                if n in ('base','cold'):
                    with httpx.Client(timeout=35, follow_redirects=False) as client:
                        result = measure(client, key, body)
                else:
                    result = measure(pool, key, body)
                cost += result['cost']
                rows[n].append(result)
                print(i, n, result['first'], 'ms，累计美元', round(cost, 6))
    for name, results in rows.items():
        print(name, '中位数。首段及前 40 字符以毫秒计，cps 为首段后的非空白字符每秒')
        for field in ['first','forty','cps']:
            values = [r[field] for r in results if r[field] is not None]
            print(field, round(median(values), 1) if values else '—', 'n =', len(values))


if __name__ == '__main__':
    main()

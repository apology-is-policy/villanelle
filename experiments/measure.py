"""measure.py VN2 CORE_OF_THE_SERVER: times of `vn2 check` with and without a policy, in turns, on one machine."""
import os, re, statistics, subprocess, sys, tempfile, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import measure_gen as gen
vn2, core = sys.argv[1:3]; server = open(core).read(); d = tempfile.mkdtemp()
ops = ['queue_writer_create', 'queue_writer_append', 'queue_writer_sync', 'queue_segment_sync', 'queue_directory_sync', 'queue_writer_close', 'queue_retire']
def ways(n):
    m = re.search(r'extern control ' + n + r'\(.*?\) ■ \{(.*?)\}( uses[^\n]*)?\n', server)
    return [w.split('⇐')[0].strip() for w in re.sub(r'\{[^{}]*\}', '', m.group(1)).split('│')]
def line(n, q): return f"{n} ▸ " + ' │ '.join(f"{w} → " + ('broken' if q == 'broken' or w == 'failed' else 'fine') for w in ways(n))
policy = 'policy p {\n' + ''.join('  %s {\n%s\n  }\n' % (q, '\n'.join('    ' + line(n, q) for n in ops)) for q in ('fine', 'broken')) + '}\nrequire client__kick satisfies p\n'
cases = [(f'{s} {n}', gen.program(s, n, 0), gen.program(s, n, 1)) for s in ('parity', 'pairs', 'calls') for n in (48, 96)] + [('the server of the port', server, server + policy)]
print(open('/proc/cpuinfo').read().split('model name')[1].split('\n')[0] if os.path.exists('/proc/cpuinfo') else '')
for name, without, with_ in cases:
    files = []
    for i, text in enumerate((without, with_)):
        files.append(f'{d}/{i}.core'); open(files[-1], 'w').write(text)
    times = ([], [])
    for turn in range(12):
        for i in ((0, 1), (1, 0))[turn % 2]:
            t = time.perf_counter(); out = subprocess.run([vn2, 'check', files[i]], capture_output=True, text=True); times[i].append(time.perf_counter() - t)
            assert ' 0 failures' in out.stdout, out.stdout[:500]
    a, b = (statistics.median(t) * 1000 for t in times)
    print(f'{name}: {a:.1f} ms without, {b:.1f} ms with a policy, {b/a:.2f} times; least {min(times[0])*1000:.1f} and {min(times[1])*1000:.1f}', flush=True)

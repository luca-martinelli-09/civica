<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { shown } from '#lib/modules.js';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import ArrowDownIcon from '@lucide/svelte/icons/arrow-down';
	import ArrowUpIcon from '@lucide/svelte/icons/arrow-up';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import ClipboardPenIcon from '@lucide/svelte/icons/clipboard-pen';
	import HandCoinsIcon from '@lucide/svelte/icons/hand-coins';
	import SearchIcon from '@lucide/svelte/icons/search';
	import UserPlusIcon from '@lucide/svelte/icons/user-plus';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	/** Home a widget: lezioni di oggi per chi insegna, da fare per la segreteria. */
	let { data }: PageProps = $props();
	const home = $derived(data.home);
	const time = (d: string) =>
		new Date(d).toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });

	type Route =
		| '/(app)/soci'
		| '/(app)/offerte'
		| '/(app)/scadenze'
		| '/(app)/banca'
		| '/(app)/staff'
		| '/(app)/tutela'
		| '/(app)/registro'
		| '/(app)/richieste';
	const todos: Record<string, { label: (n: { count: number }) => string; route: Route }> = {
		to_record: { label: m.home_todo_to_record, route: '/(app)/registro' },
		applications: { label: m.home_todo_applications, route: '/(app)/soci' },
		enrollments: { label: m.home_todo_enrollments, route: '/(app)/offerte' },
		overdue: { label: m.home_todo_overdue, route: '/(app)/scadenze' },
		bank: { label: m.home_todo_bank, route: '/(app)/banca' },
		claims: { label: m.home_todo_claims, route: '/(app)/staff' },
		ibans: { label: m.home_todo_ibans, route: '/(app)/staff' },
		conduct: { label: m.home_todo_conduct, route: '/(app)/tutela' },
		requests: { label: m.home_todo_requests, route: '/(app)/richieste' }
	};
	const names: Record<string, () => string> = {
		lessons: m.home_widget_lessons,
		todos: m.home_widget_todos,
		payments_today: m.home_widget_payments,
		portal: m.home_widget_portal
	};

	// personalizzazione: ordine e scelta
	let open = $state(false);
	let order = $state<{ code: string; on: boolean }[]>([]);
	function customize() {
		order = [
			...home.widgets.map((code) => ({ code, on: true })),
			...home.available
				.filter((w) => !home.widgets.includes(w))
				.map((code) => ({ code, on: false }))
		];
		open = true;
	}
	function move(i: number, by: number) {
		const next = [...order];
		[next[i], next[i + by]] = [next[i + by], next[i]];
		order = next;
	}
	const save = () =>
		api('/home/layout', {
			method: 'PUT',
			body: {
				widgets: order.filter((w) => w.on).map((w) => w.code)
			} satisfies Schemas['HomeLayout']
		});
	async function reset() {
		await api('/home/layout', {
			method: 'PUT',
			body: { widgets: null } satisfies Schemas['HomeLayout']
		});
		open = false;
		await invalidateAll();
	}
	// apre la ricerca del menu, la stessa di Ctrl K
	const openSearch = () =>
		window.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true }));
</script>

<svelte:head>
	<title>{m.nav_home()} · {m.app_name()}</title>
</svelte:head>

<PageHeader
	title={m.home_greeting({ name: data.me.first_name })}
	description={data.site?.name ?? undefined}
>
	<Button variant="outline" size="sm" onclick={customize}>{m.home_customize()}</Button>
</PageHeader>

<!-- le tre cose che si fanno più spesso allo sportello -->
<nav aria-label={m.home_quick()} class="flex flex-wrap gap-2">
	<Button variant="outline" onclick={openSearch}>
		<SearchIcon data-icon="inline-start" />
		{m.home_quick_search()}
		<kbd class="ml-1 hidden text-xs text-muted-foreground sm:inline">Ctrl K</kbd>
	</Button>
	{#if shown('/(app)/persone', data.me.hidden_modules)}
		<Button variant="outline" href={resolve('/(app)/persone/nuova')}>
			<UserPlusIcon data-icon="inline-start" />
			{m.person_new()}
		</Button>
	{/if}
	{#if shown('/(app)/offerte', data.me.hidden_modules)}
		<Button variant="outline" href={resolve('/(app)/offerte')}>
			<ClipboardPenIcon data-icon="inline-start" />
			{m.home_quick_enroll()}
		</Button>
	{/if}
	{#if shown('/(app)/cassa', data.me.hidden_modules)}
		<Button variant="outline" href={resolve('/(app)/cassa')}>
			<HandCoinsIcon data-icon="inline-start" />
			{m.home_quick_cash()}
		</Button>
	{/if}
</nav>

<div class="grid items-start gap-4 lg:grid-cols-2 2xl:grid-cols-3">
	{#each home.widgets as w (w)}
		{#if w === 'lessons'}
			<Card.Root>
				<Card.Header>
					<Card.Title><h2>{m.home_widget_lessons()}</h2></Card.Title>
				</Card.Header>
				<Card.Content>
					{#if home.lessons.length === 0}
						<p class="text-sm text-muted-foreground">{m.home_no_lessons()}</p>
					{:else}
						<ul class="flex flex-col divide-y">
							{#each home.lessons as l (l.id)}
								<li>
									<a
										href={resolve('/(app)/registro/[id]', { id: l.id })}
										class="flex min-h-12 items-center gap-3 py-2 text-sm outline-none hover:bg-muted/50 focus-visible:ring-[3px] focus-visible:ring-ring"
									>
										<span class="w-24 tabular-nums">{time(l.starts_at)}–{time(l.ends_at)}</span>
										<span class="flex-1">
											<span class="block font-medium">{l.offer_name}</span>
											{#if l.space_name}<span class="text-muted-foreground">{l.space_name}</span
												>{/if}
										</span>
										<Badge variant={l.state ? 'secondary' : 'outline'}>
											{l.state_label ?? m.home_to_record()}
										</Badge>
										<ChevronRightIcon class="text-muted-foreground" />
									</a>
								</li>
							{/each}
						</ul>
					{/if}
				</Card.Content>
			</Card.Root>
		{:else if w === 'todos'}
			<Card.Root>
				<Card.Header>
					<Card.Title><h2>{m.home_widget_todos()}</h2></Card.Title>
				</Card.Header>
				<Card.Content>
					{#if home.todos.length === 0}
						<p class="text-sm text-muted-foreground">{m.home_nothing_to_do()}</p>
					{:else}
						<ul class="-my-2 flex flex-col divide-y">
							{#each home.todos as t (t.code)}
								{@const todo = todos[t.code]}
								{#if todo}
									<li>
										<a
											href={resolve(todo.route)}
											class="flex min-h-10 items-center gap-3 py-2 text-sm outline-none hover:bg-muted/50 focus-visible:ring-[3px] focus-visible:ring-ring"
										>
											<span class="flex-1">{todo.label({ count: t.count })}</span>
											<Badge>{t.count}</Badge>
											<ChevronRightIcon class="text-muted-foreground" />
										</a>
									</li>
								{/if}
							{/each}
						</ul>
					{/if}
				</Card.Content>
			</Card.Root>
		{:else if w === 'payments_today' && home.payments_today}
			<Card.Root>
				<Card.Header>
					<Card.Title><h2>{m.home_widget_payments()}</h2></Card.Title>
					<Card.Description>
						{m.home_payments_count({ count: home.payments_today.count })}
					</Card.Description>
					{#if shown('/(app)/cassa', data.me.hidden_modules)}
						<Card.Action>
							<Button size="sm" variant="ghost" href={resolve('/(app)/cassa')}
								>{m.nav_cash()}</Button
							>
						</Card.Action>
					{/if}
				</Card.Header>
				<Card.Content>
					<span class="text-3xl font-[650] tabular-nums"
						>{money(home.payments_today.total_cents)}</span
					>
				</Card.Content>
			</Card.Root>
		{:else if w === 'portal'}
			<Card.Root>
				<Card.Header>
					<Card.Title><h2>{m.home_widget_portal()}</h2></Card.Title>
					<Card.Description>{m.home_portal_hint({ count: home.family })}</Card.Description>
					<Card.Action>
						<Button size="sm" variant="outline" href={resolve('/portale')}
							>{m.home_open_portal()}</Button
						>
					</Card.Action>
				</Card.Header>
			</Card.Root>
		{/if}
	{/each}

	{#if data.tasks.some((t) => t.overdue || t.category === 'waiting')}
		{@const late = data.tasks.filter((t) => t.overdue)}
		{@const waiting = data.tasks.filter((t) => !t.overdue && t.category === 'waiting')}
		<Card.Root>
			<Card.Header>
				<Card.Title><h2>{m.nav_my_tasks()}</h2></Card.Title>
				<Card.Description>
					{m.home_tasks_summary({ overdue: late.length, waiting: waiting.length })}
				</Card.Description>
				<Card.Action>
					<Button size="sm" variant="ghost" href={resolve('/(app)/cose-da-fare')}>
						{m.home_tasks_open()}
					</Button>
				</Card.Action>
			</Card.Header>
			<Card.Content>
				<ul class="flex flex-col divide-y">
					{#each [...late, ...waiting].slice(0, 5) as t (t.id)}
						<li class="flex min-h-12 items-center gap-3 py-2 text-sm">
							<span class="flex-1 font-medium">{t.title}</span>
							<Badge variant={t.overdue ? 'destructive' : 'outline'}>{t.status_name}</Badge>
						</li>
					{/each}
				</ul>
			</Card.Content>
		</Card.Root>
	{/if}
</div>

<FormDialog
	bind:open
	title={m.home_customize()}
	description={m.home_customize_hint()}
	onsubmit={save}
>
	<ul class="flex flex-col gap-1">
		{#each order as w, i (w.code)}
			<li class="flex items-center gap-2">
				<label class="flex min-h-11 flex-1 items-center gap-3 text-sm">
					<Checkbox bind:checked={w.on} />
					{names[w.code]?.() ?? w.code}
				</label>
				<Button
					size="icon-sm"
					variant="ghost"
					aria-label={m.home_move_up()}
					disabled={i === 0}
					onclick={() => move(i, -1)}
				>
					<ArrowUpIcon />
				</Button>
				<Button
					size="icon-sm"
					variant="ghost"
					aria-label={m.home_move_down()}
					disabled={i === order.length - 1}
					onclick={() => move(i, 1)}
				>
					<ArrowDownIcon />
				</Button>
			</li>
		{/each}
	</ul>
	<Button variant="link" class="self-start px-0" onclick={reset}>{m.home_reset()}</Button>
</FormDialog>

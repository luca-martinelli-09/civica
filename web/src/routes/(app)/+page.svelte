<script lang="ts">
	import { searchShortcut } from '#lib/search-dialog.svelte.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import SortableList from '#lib/components/app/sortable-list.svelte';
	import { opens } from '#lib/modules.js';
	import { reload } from '#lib/reload.js';
	import { resolve } from '$app/paths';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import ClipboardPenIcon from '@lucide/svelte/icons/clipboard-pen';
	import HandCoinsIcon from '@lucide/svelte/icons/hand-coins';
	import SearchIcon from '@lucide/svelte/icons/search';
	import UserPlusIcon from '@lucide/svelte/icons/user-plus';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import MonthBars from '#lib/components/home/month-bars.svelte';
	import RankBars from '#lib/components/home/rank-bars.svelte';
	import { number, time } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	/** Home a widget: lezioni di oggi per chi insegna, da fare per la segreteria. */
	let { data }: PageProps = $props();
	const home = $derived(data.home);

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
		members: m.home_widget_members,
		revenue: m.home_widget_revenue,
		deadlines: m.home_widget_deadlines,
		top_offers: m.home_widget_top_offers,
		enrolled_by_section: m.home_widget_enrolled_by_section,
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
		await reload();
	}
	// apre la ricerca del menu, la stessa di Ctrl K
	const openSearch = () =>
		window.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true }));
</script>

<svelte:head>
	<title>{m.nav_home()} · {data.site.name}</title>
</svelte:head>

<PageHeader
	title={m.home_greeting({ name: data.me.first_name })}
	description={data.site?.name ?? undefined}
>
	<Button variant="outline" size="sm" onclick={customize}>{m.home_customize()}</Button>
</PageHeader>

<!-- le tre cose che si fanno più spesso allo sportello -->
<nav aria-label={m.home_quick()} class="flex flex-wrap gap-2">
	{#if data.me.permissions.includes('person.read')}
		<Button variant="outline" onclick={openSearch}>
			<SearchIcon data-icon="inline-start" />
			{m.home_quick_search()}
			<kbd class="ml-1 hidden text-xs text-muted-foreground sm:inline">{searchShortcut()}</kbd>
		</Button>
	{/if}
	{#if data.me.permissions.includes('person.write')}
		<Button variant="outline" href={resolve('/(app)/persone/nuova')}>
			<UserPlusIcon data-icon="inline-start" />
			{m.person_new()}
		</Button>
	{/if}
	{#if opens('/(app)/offerte', data.me) && data.me.permissions.includes('enrollment.write')}
		<Button variant="outline" href={resolve('/(app)/offerte')}>
			<ClipboardPenIcon data-icon="inline-start" />
			{m.home_quick_enroll()}
		</Button>
	{/if}
	{#if opens('/(app)/cassa', data.me)}
		<Button variant="outline" href={resolve('/(app)/cassa')}>
			<HandCoinsIcon data-icon="inline-start" />
			{m.home_quick_cash()}
		</Button>
	{/if}
</nav>

<div
	class="grid items-stretch gap-4 lg:grid-cols-2 2xl:grid-cols-3 lg:[&>:last-child:nth-child(odd)]:col-span-2 2xl:[&>:last-child:nth-child(odd)]:col-span-1"
>
	{#each home.widgets as w (w)}
		{#if w === 'lessons'}
			<PageSection title={m.home_widget_lessons()}>
				{#if home.lessons.length === 0}
					<EmptyState title={m.home_no_lessons()} />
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
										{#if l.space_name}<span class="text-muted-foreground">{l.space_name}</span>{/if}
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
			</PageSection>
		{:else if w === 'todos'}
			<PageSection title={m.home_widget_todos()}>
				{#if home.todos.length === 0}
					<EmptyState title={m.home_nothing_to_do()} />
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
			</PageSection>
		{:else if w === 'payments_today' && home.payments_today}
			{@const pay = home.payments_today}
			<PageSection title={m.home_widget_payments()}>
				{#snippet description()}{m.home_payments_count({ count: pay.count })}{/snippet}
				{#snippet action()}
					{#if opens('/(app)/cassa', data.me)}
						<Button size="sm" variant="ghost" href={resolve('/(app)/cassa')}>{m.nav_cash()}</Button>
					{/if}
				{/snippet}
				<span class="text-3xl font-[650] tabular-nums">{money(pay.total_cents)}</span>
			</PageSection>
		{:else if w === 'members' && home.members}
			<PageSection title={m.home_widget_members()}>
				{#snippet description()}{m.home_members_hint()}{/snippet}
				{#snippet action()}
					{#if opens('/(app)/soci', data.me)}
						<Button size="sm" variant="ghost" href={resolve('/(app)/soci')}
							>{m.nav_members()}</Button
						>
					{/if}
				{/snippet}
				<span class="text-3xl font-[650] tabular-nums">{number(home.members.active)}</span>
				<MonthBars months={home.members.months} label={m.home_widget_members()} show={number} />
			</PageSection>
		{:else if w === 'revenue' && home.revenue}
			<PageSection title={m.home_widget_revenue()}>
				{#snippet description()}{m.home_revenue_hint()}{/snippet}
				{#snippet action()}
					{#if opens('/(app)/contabilita', data.me)}
						<Button size="sm" variant="ghost" href={resolve('/(app)/contabilita')}
							>{m.nav_ledger()}</Button
						>
					{/if}
				{/snippet}
				<dl class="flex flex-wrap gap-x-8 gap-y-2">
					{#each [[m.home_revenue_month(), home.revenue.month_cents], [m.home_revenue_year(), home.revenue.year_cents]] as const as [label, cents] (label)}
						<div>
							<dt class="text-sm text-muted-foreground">{label}</dt>
							<dd class="text-2xl font-[650] tabular-nums">{money(cents)}</dd>
						</div>
					{/each}
				</dl>
				<MonthBars months={home.revenue.months} label={m.home_widget_revenue()} show={money} />
			</PageSection>
		{:else if w === 'deadlines' && home.deadlines}
			{@const d = home.deadlines}
			<PageSection title={m.home_widget_deadlines()}>
				{#if d.overdue_count === 0 && d.documents.length === 0}
					<EmptyState title={m.home_no_deadlines()} />
				{:else}
					<ul class="-my-2 flex flex-col divide-y">
						{#if d.overdue_count > 0}
							<li>
								<a
									href={resolve('/(app)/scadenze')}
									class="flex min-h-10 items-center gap-3 py-2 text-sm outline-none hover:bg-muted/50 focus-visible:ring-[3px] focus-visible:ring-ring"
								>
									<span class="flex-1">{m.home_overdue()}</span>
									<span class="tabular-nums">{money(d.overdue_cents)}</span>
									<Badge>{d.overdue_count}</Badge>
									<ChevronRightIcon class="text-muted-foreground" />
								</a>
							</li>
						{/if}
						{#each d.documents as doc (doc.document_type_id)}
							<li class="flex min-h-10 flex-wrap items-center gap-2 py-2 text-sm">
								<span class="flex-1">{doc.name}</span>
								{#if doc.expired}<Badge variant="destructive"
										>{m.home_expired({ count: doc.expired })}</Badge
									>{/if}
								{#if doc.expiring}<Badge variant="outline"
										>{m.home_expiring({ count: doc.expiring })}</Badge
									>{/if}
							</li>
						{/each}
					</ul>
				{/if}
			</PageSection>
		{:else if w === 'top_offers' && home.top_offers}
			<PageSection title={m.home_widget_top_offers()}>
				{#snippet description()}{m.home_top_hint()}{/snippet}
				{#if home.top_offers.length}
					<RankBars
						rows={home.top_offers.map((o) => ({
							id: o.offer_id,
							name: o.name,
							value: o.presences,
							href: resolve('/(app)/offerte/[id]', { id: o.offer_id })
						}))}
					/>
				{:else}
					<EmptyState title={m.home_top_none()} />
				{/if}
			</PageSection>
		{:else if w === 'enrolled_by_section' && home.enrolled_by_section}
			<PageSection title={m.home_widget_enrolled_by_section()}>
				{#if home.enrolled_by_section.length}
					<RankBars
						rows={home.enrolled_by_section.map((s) => ({
							id: s.section_id,
							name: s.name,
							value: s.count
						}))}
					/>
				{:else}
					<EmptyState title={m.home_no_enrolled()} />
				{/if}
			</PageSection>
		{:else if w === 'portal'}
			<PageSection title={m.home_widget_portal()}>
				{#snippet description()}{m.home_portal_hint({ count: home.family })}{/snippet}
				{#snippet action()}<Button size="sm" variant="outline" href={resolve('/portale')}
						>{m.home_open_portal()}</Button
					>{/snippet}
			</PageSection>
		{/if}
	{/each}

	{#if data.tasks.some((t) => t.overdue || t.category === 'waiting')}
		{@const late = data.tasks.filter((t) => t.overdue)}
		{@const waiting = data.tasks.filter((t) => !t.overdue && t.category === 'waiting')}
		<PageSection title={m.nav_my_tasks()}>
			{#snippet description()}{m.home_tasks_summary({
					overdue: late.length,
					waiting: waiting.length
				})}{/snippet}
			{#snippet action()}<Button size="sm" variant="ghost" href={resolve('/(app)/cose-da-fare')}>
					{m.home_tasks_open()}
				</Button>{/snippet}
			<ul class="flex flex-col divide-y">
				{#each [...late, ...waiting].slice(0, 5) as t (t.id)}
					<li class="flex min-h-12 items-center gap-3 py-2 text-sm">
						<span class="flex-1 font-medium">{t.title}</span>
						<Badge variant={t.overdue ? 'destructive' : 'outline'}>{t.status_name}</Badge>
					</li>
				{/each}
			</ul>
		</PageSection>
	{/if}
</div>

<FormDialog
	bind:open
	title={m.home_customize()}
	description={m.home_customize_hint()}
	onsubmit={save}
>
	<SortableList bind:items={order} name={(w) => names[w.code]?.() ?? w.code}>
		{#snippet row(w)}
			<label class="flex min-h-11 flex-1 items-center gap-3 text-sm">
				<Checkbox bind:checked={w.on} />
				{names[w.code]?.() ?? w.code}
			</label>
		{/snippet}
	</SortableList>
	<Button variant="link" class="self-start px-0" onclick={reset}>{m.home_reset()}</Button>
</FormDialog>

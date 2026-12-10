<script lang="ts">
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import DocumentDialog from '#lib/components/accounting/document-dialog.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { toast } from '#lib/toast.svelte.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	type Row = {
		id: string;
		kind: 'invoice' | 'estimate';
		number: string;
		issued_on: string;
		party: string;
		total_cents: number;
		/** `issued` per le fatture; per i preventivi lo stato del preventivo. */
		status: string;
		note: string | null;
		estimate: Schemas['Estimate'] | null;
	};
	const rows = $derived<Row[]>(
		[
			...data.invoices.map((i): Row => ({
				id: i.id,
				kind: 'invoice',
				number: i.number,
				issued_on: i.issued_on,
				party: i.party_name ?? '—',
				total_cents: i.total_cents,
				status: 'issued',
				note: null,
				estimate: null
			})),
			...data.estimates.map((e): Row => ({
				id: e.id,
				kind: 'estimate',
				number: e.number,
				issued_on: e.issued_on,
				party: e.party_name ?? '—',
				total_cents: e.total_cents,
				status: e.status,
				note: e.invoice_number ? m.estimate_became({ number: e.invoice_number }) : null,
				estimate: e
			}))
		].sort((a, b) => b.issued_on.localeCompare(a.issued_on))
	);

	const statusLabel: Record<string, () => string> = {
		issued: m.docs_history_issued,
		open: m.estimate_open,
		accepted: m.estimate_accepted,
		rejected: m.estimate_rejected,
		invoiced: m.estimate_invoiced
	};
	const kinds: [string, () => string][] = [
		['', m.pay_filter_all],
		['invoice', m.docs_tab_invoices],
		['estimate', m.docs_tab_estimates]
	];
	let kind = $state('');
	let status = $state('');
	let year = $state('');
	let q = $state('');
	const years = $derived([...new Set(rows.map((r) => r.issued_on.slice(0, 4)))].sort().reverse());
	const shown = $derived(
		rows.filter(
			(r) =>
				(!kind || r.kind === kind) &&
				(!status || r.status === status) &&
				(!year || r.issued_on.startsWith(year)) &&
				(!q || `${r.number} ${r.party}`.toLowerCase().includes(q.trim().toLowerCase()))
		)
	);
	const total = $derived(shown.reduce((s, r) => s + r.total_cents, 0));
	const date = (iso: string) => new Date(`${iso}T00:00`).toLocaleDateString(getLocale());
	const pdf = (r: Row) =>
		r.kind === 'invoice' ? `/api/fiscal-documents/${r.id}/pdf` : `/api/estimates/${r.id}/pdf`;

	let dialogOpen = $state(false);
	let dialogKind = $state<'invoice' | 'estimate'>('invoice');
	let editing = $state<Schemas['Estimate'] | null>(null);
	function create(k: 'invoice' | 'estimate') {
		editing = null;
		dialogKind = k;
		dialogOpen = true;
	}

	let error = $state<string | null>(null);
	let notice = $state<string | null>(null);
	async function act(path: string, body?: Schemas['EstimateStatus']) {
		error = null;
		try {
			await api(path, { method: 'POST', body });
			toast(m.done());
			await invalidateAll();
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' ')
					: m.error_internal();
		}
	}
</script>

<PageHeader title={m.docs_title()} description={m.docs_description()}>
	<Button onclick={() => create('invoice')}>
		<PlusIcon data-icon="inline-start" />
		{m.invoice_new()}
	</Button>
	<Button variant="outline" onclick={() => create('estimate')}>{m.estimate_new()}</Button>
</PageHeader>

{#if error}<ErrorAlert message={error} />{/if}
{#if notice}
	<Alert.Root>
		<Alert.Title>{m.docs_not_available()}</Alert.Title>
		<Alert.Description>{notice}</Alert.Description>
	</Alert.Root>
{/if}

{#snippet menu(r: Row)}
	<DropdownMenu.Root>
		<DropdownMenu.Trigger>
			{#snippet child({ props })}
				<Button
					{...props}
					variant="ghost"
					size="icon-sm"
					aria-label={m.pay_actions({ name: r.number })}
				>
					<EllipsisIcon />
				</Button>
			{/snippet}
		</DropdownMenu.Trigger>
		<DropdownMenu.Content align="end">
			<DropdownMenu.Item>
				{#snippet child({ props })}
					<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- file dell'API -->
					<a {...props} href={pdf(r)} target="_blank">{m.docs_open_pdf()}</a>
				{/snippet}
			</DropdownMenu.Item>
			{#if r.kind === 'invoice'}
				<DropdownMenu.Item>
					{#snippet child({ props })}
						<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- file dell'API -->
						<a {...props} href="/api/invoices/{r.id}/xml" download>{m.docs_download_xml()}</a>
					{/snippet}
				</DropdownMenu.Item>
				<DropdownMenu.Separator />
				<DropdownMenu.Item onSelect={() => (notice = m.docs_credit_note_missing())}>
					{m.credit_note_action()}
				</DropdownMenu.Item>
			{:else if r.estimate}
				{@const e = r.estimate}
				{#if e.status === 'open'}
					<DropdownMenu.Item onSelect={() => ((editing = e), (dialogOpen = true))}>
						{m.estimate_edit()}
					</DropdownMenu.Item>
					<DropdownMenu.Item
						onSelect={() => act(`/estimates/${e.id}/status`, { status: 'accepted' })}
					>
						{m.estimate_accept()}
					</DropdownMenu.Item>
					<DropdownMenu.Item
						onSelect={() => act(`/estimates/${e.id}/status`, { status: 'rejected' })}
					>
						{m.estimate_reject()}
					</DropdownMenu.Item>
				{:else if e.status === 'rejected'}
					<DropdownMenu.Item onSelect={() => act(`/estimates/${e.id}/status`, { status: 'open' })}>
						{m.estimate_reopen()}
					</DropdownMenu.Item>
				{/if}
				{#if e.status === 'open' || e.status === 'accepted'}
					<DropdownMenu.Separator />
					<DropdownMenu.Item onSelect={() => act(`/estimates/${e.id}/invoice`)}>
						{m.estimate_to_invoice()}
					</DropdownMenu.Item>
				{/if}
			{/if}
		</DropdownMenu.Content>
	</DropdownMenu.Root>
{/snippet}

<section class="flex flex-col gap-4" aria-label={m.docs_title()}>
	<div class="flex flex-wrap items-end gap-2">
		<div role="group" aria-label={m.docs_kind_filter()} class="flex flex-wrap gap-1">
			{#each kinds as [value, label] (value)}
				<Button
					size="sm"
					variant={kind === value ? 'secondary' : 'ghost'}
					aria-pressed={kind === value}
					onclick={() => ((kind = value), (status = ''))}>{label()}</Button
				>
			{/each}
		</div>
		<div class="ml-auto flex flex-wrap gap-2">
			{#if kind === 'estimate'}
				<Choice
					class="w-40"
					aria-label={m.pay_col_status()}
					items={[
						{ value: '', label: m.pay_filter_all() },
						...['open', 'accepted', 'rejected', 'invoiced'].map((s) => ({
							value: s,
							label: statusLabel[s]()
						}))
					]}
					bind:value={status}
				/>
			{/if}
			{#if years.length > 1}
				<Choice
					class="w-36"
					aria-label={m.pay_filter_year()}
					items={[
						{ value: '', label: m.pay_filter_all_years() },
						...years.map((y) => ({ value: y, label: y }))
					]}
					bind:value={year}
				/>
			{/if}
			<Input
				class="w-56"
				type="search"
				placeholder={m.docs_search()}
				aria-label={m.docs_search()}
				bind:value={q}
			/>
		</div>
	</div>

	{#if rows.length === 0}
		<Empty.Root class="rounded-2xl border bg-card">
			<Empty.Header>
				<Empty.Title>{m.docs_history_empty()}</Empty.Title>
				<Empty.Description>{m.docs_empty_hint()}</Empty.Description>
			</Empty.Header>
			<Empty.Content>
				<Button size="sm" onclick={() => create('invoice')}>{m.invoice_new()}</Button>
			</Empty.Content>
		</Empty.Root>
	{:else if shown.length === 0}
		<p class="rounded-xl border bg-card p-6 text-center text-sm text-muted-foreground">
			{m.docs_none_filtered()}
		</p>
	{:else}
		<div class="hidden overflow-hidden rounded-xl border bg-card md:block">
			<Table.Root>
				<Table.Header>
					<Table.Row>
						<Table.Head>{m.docs_history_kind()}</Table.Head>
						<Table.Head>{m.pay_col_date()}</Table.Head>
						<Table.Head>{m.docs_recipient()}</Table.Head>
						<Table.Head class="text-right">{m.pay_col_amount()}</Table.Head>
						<Table.Head>{m.pay_col_status()}</Table.Head>
						<Table.Head class="w-10"><span class="sr-only">{m.person_more()}</span></Table.Head>
					</Table.Row>
				</Table.Header>
				<Table.Body>
					{#each shown as r (r.kind + r.id)}
						<Table.Row>
							<Table.Cell class="whitespace-normal">
								<span class="font-medium"
									>{r.kind === 'invoice' ? m.docs_history_invoice() : m.docs_history_estimate()}
									{r.number}</span
								>
								{#if r.note}<span class="block text-xs text-muted-foreground">{r.note}</span>{/if}
							</Table.Cell>
							<Table.Cell class="tabular-nums">{date(r.issued_on)}</Table.Cell>
							<Table.Cell class="whitespace-normal">{r.party}</Table.Cell>
							<Table.Cell class="text-right tabular-nums">{money(r.total_cents)}</Table.Cell>
							<Table.Cell>
								<Badge variant={r.status === 'rejected' ? 'destructive' : 'outline'}
									>{statusLabel[r.status]?.() ?? r.status}</Badge
								>
							</Table.Cell>
							<Table.Cell>{@render menu(r)}</Table.Cell>
						</Table.Row>
					{/each}
				</Table.Body>
				<Table.Footer>
					<Table.Row>
						<Table.Cell colspan={3} class="font-medium">{m.pay_total_row()}</Table.Cell>
						<Table.Cell class="text-right font-medium tabular-nums">{money(total)}</Table.Cell>
						<Table.Cell colspan={2}></Table.Cell>
					</Table.Row>
				</Table.Footer>
			</Table.Root>
		</div>
		<ul class="flex flex-col gap-2 md:hidden">
			{#each shown as r (r.kind + r.id)}
				<li class="flex items-start gap-2 rounded-xl border bg-card p-3 text-sm">
					<div class="flex min-w-0 flex-1 flex-col gap-1">
						<span class="font-medium"
							>{r.kind === 'invoice' ? m.docs_history_invoice() : m.docs_history_estimate()}
							{r.number}</span
						>
						<span class="text-muted-foreground">{r.party} · {date(r.issued_on)}</span>
						<span class="flex items-center gap-2">
							<Badge variant={r.status === 'rejected' ? 'destructive' : 'outline'}
								>{statusLabel[r.status]?.() ?? r.status}</Badge
							>
							<span class="ml-auto font-semibold tabular-nums">{money(r.total_cents)}</span>
						</span>
					</div>
					{@render menu(r)}
				</li>
			{/each}
		</ul>
	{/if}
</section>

<DocumentDialog bind:open={dialogOpen} entities={data.entities} {editing} kind={dialogKind} />

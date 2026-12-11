<script lang="ts">
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { tick } from 'svelte';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import QrCamera from '#lib/components/qr-camera.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Il giro di un armadio: si leggono i QR, le differenze compaiono man mano. */
	let { data }: PageProps = $props();
	const s = $derived(data.detail.session);
	const open = $derived(!s.closed_at);

	let code = $state('');
	let condition = $state('');
	let last = $state<Schemas['StocktakeLine'] | null>(null);
	let error = $state<string | null>(null);
	let busy = $state(false);
	let input = $state<HTMLInputElement | null>(null);

	async function scan(read: string) {
		busy = true;
		error = null;
		try {
			last = await api<Schemas['StocktakeLine']>(`/inventory-sessions/${s.id}/scan`, {
				method: 'POST',
				body: { code: read, condition: condition || null } satisfies Schemas['StocktakeScan']
			});
			await invalidateAll();
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		} finally {
			busy = false;
		}
	}
	async function submit(e: SubmitEvent) {
		e.preventDefault();
		// il campo si svuota subito: si può già scrivere il codice successivo
		const read = code;
		code = '';
		await scan(read);
		await tick();
		input?.focus();
	}

	let closeOpen = $state(false);
	let apply = $state(true);
	const close = () =>
		api(`/inventory-sessions/${s.id}/close`, {
			method: 'POST',
			body: { apply_changes: apply } satisfies Schemas['CloseInput']
		});

	const results: Record<string, () => string> = {
		pending: m.stocktake_pending,
		found: m.stocktake_found,
		changed: m.stocktake_changed,
		missing: m.stocktake_missing,
		unregistered: m.stocktake_unregistered,
		on_loan: m.stocktake_on_loan
	};
	const order = ['pending', 'missing', 'changed', 'unregistered', 'on_loan', 'found'];
	const groups = $derived(
		order
			.map((r) => [r, data.detail.lines.filter((l) => l.result === r)] as const)
			.filter(([, lines]) => lines.length)
	);
	type Line = Schemas['StocktakeLine'];
	const columns: Column<Line>[] = [
		{ label: m.inventory_code(), cell: lineCode },
		{ label: m.inventory_name(), cell: lineName, primary: true },
		{ label: m.inventory_status(), cell: lineDetail, has: (l) => !!lineDetailText(l) }
	];
	const lineDetailText = (l: Line) =>
		[
			l.result === 'changed' && l.location !== s.location ? l.location : '',
			l.result === 'changed' && l.seen_condition !== l.condition
				? conditionLabel(l.seen_condition)
				: '',
			l.holder_name
		]
			.filter(Boolean)
			.join(' · ');
	const conditionLabel = (c?: string | null) =>
		c ? (data.options.conditions.find((x) => x.code === c)?.label ?? c) : '';
</script>

{#snippet lineCode(l: Line)}<span class="font-mono">{l.code}</span>{/snippet}
{#snippet lineName(l: Line)}
	{#if l.asset_id}
		<a
			class="underline-offset-2 hover:underline"
			href={resolve('/(app)/inventario/[id]', { id: l.asset_id })}>{l.name}</a
		>
	{:else}
		<span class="text-muted-foreground">—</span>
	{/if}
{/snippet}
{#snippet lineDetail(l: Line)}
	<span class="text-muted-foreground">{lineDetailText(l)}</span>
{/snippet}

<svelte:head><title>{s.location} · {m.app_name()}</title></svelte:head>

<PageHeader
	title={s.location}
	crumbs={[
		{ label: m.inventory_title(), href: resolve('/(app)/inventario') },
		{ label: m.stocktake_title(), href: resolve('/(app)/inventario/giri') }
	]}
>
	<Badge variant={open ? 'secondary' : 'outline'}>
		{open ? m.stocktake_open() : m.stocktake_closed()}
	</Badge>
	<Button variant="outline" href={`/api/inventory-sessions/${s.id}/report?format=pdf`} download>
		<FileDownIcon data-icon="inline-start" />
		{m.stocktake_report()}
	</Button>
	{#if open}
		<Button variant="outline" onclick={() => (closeOpen = true)}>{m.stocktake_close()}</Button>
	{/if}
</PageHeader>

<div class="grid items-start gap-4 lg:grid-cols-[1fr_1.4fr]">
	{#if open}
		<Card.Root>
			<Card.Header>
				<Card.Title><h2>{m.stocktake_scan()}</h2></Card.Title>
				<Card.Description>{m.stocktake_scan_hint()}</Card.Description>
			</Card.Header>
			<Card.Content class="flex flex-col gap-3">
				<form class="flex gap-2" onsubmit={submit}>
					<Input
						aria-label={m.inventory_code()}
						class="h-12 font-mono text-lg uppercase"
						autocomplete="off"
						required
						bind:ref={input}
						bind:value={code}
					/>
					<Button type="submit" class="h-12" disabled={busy}>
						{#if busy}<Spinner data-icon="inline-start" />{/if}
						{m.checkin_check()}
					</Button>
				</form>
				<Field.Field>
					<Field.FieldLabel for="sc-condition">{m.stocktake_condition()}</Field.FieldLabel>
					<Choice
						id="sc-condition"
						items={[
							{ value: '', label: m.stocktake_condition_same() },
							...data.options.conditions.map((c) => ({ value: c.code, label: c.label }))
						]}
						bind:value={condition}
					/>
				</Field.Field>
				<QrCamera onscan={scan} {busy} />
				{#if error}<ErrorAlert message={error} />{/if}
				{#if last}
					<p class="rounded-md border p-3 text-sm" role="status">
						<span class="font-mono font-semibold">{last.code}</span>
						{last.name ?? ''} · <strong>{results[last.result]?.()}</strong>
					</p>
				{/if}
			</Card.Content>
		</Card.Root>
	{/if}

	<Card.Root class={open ? '' : 'lg:col-span-2'}>
		<Card.Header>
			<Card.Title><h2>{m.stocktake_differences()}</h2></Card.Title>
		</Card.Header>
		<Card.Content class="flex flex-col gap-4">
			{#each groups as [result, lines] (result)}
				<section class="flex flex-col gap-1">
					<h3 class="text-sm font-semibold">{results[result]?.()} · {lines.length}</h3>
					<DataTable
						rows={lines}
						key={(l) => l.code}
						label={results[result]?.() ?? result}
						{columns}
					/>
				</section>
			{/each}
		</Card.Content>
	</Card.Root>
</div>

<FormDialog
	bind:open={closeOpen}
	title={m.stocktake_close()}
	description={m.stocktake_close_hint()}
	onsubmit={close}
>
	<label class="flex min-h-11 items-center gap-3 text-sm">
		<Checkbox bind:checked={apply} />
		{m.stocktake_apply()}
	</label>
</FormDialog>

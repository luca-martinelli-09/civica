<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import ScanResult from '#lib/components/checkin/scan-result.svelte';
	import QrCamera from '#lib/components/qr-camera.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** L'ingresso dalla segreteria: una lista e il codice della prenotazione, scritto, letto dal
	 * lettore o inquadrato. I volontari usano la pagina /ingresso col loro codice. */
	let { data }: PageProps = $props();

	let list = $state('');
	$effect(() => {
		list ||= data.lists[0]?.id ?? '';
	});
	const chosen = $derived(data.lists.find((l) => l.id === list));
	let code = $state('');
	let result = $state<Schemas['ScanResult'] | null>(null);
	let error = $state<string | null>(null);
	let busy = $state(false);
	async function scan(value: string) {
		if (!value.trim() || !list) return;
		busy = true;
		error = null;
		result = null;
		try {
			result = await api<Schemas['ScanResult']>(`/checkin-lists/${list}/scan`, {
				method: 'POST',
				body: { code: value } satisfies Schemas['ScanInput']
			});
			code = '';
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
</script>

<svelte:head><title>{m.booking_entry()} · {m.app_name()}</title></svelte:head>

<PageHeader
	crumbs={[{ label: m.bookings_title(), href: resolve('/(app)/prenotazioni') }]}
	title={m.booking_entry()}
	description={m.booking_entry_description()}
/>

<Card.Root>
	<Card.Content class="flex flex-col gap-4">
		{#if data.lists.length === 0}
			<EmptyState title={m.checkin_none_anywhere()}>
				{#snippet action()}
					<Button variant="outline" href={resolve('/(app)/prenotazioni/spazi')}>
						{m.nav_bookable()}
					</Button>
				{/snippet}
			</EmptyState>
		{:else}
			<div class="flex flex-wrap items-end gap-3">
				<Field.Field class="w-80">
					<Field.FieldLabel for="entry-list">{m.checkin_list()}</Field.FieldLabel>
					<Choice
						id="entry-list"
						items={data.lists.map((l) => ({ value: l.id, label: `${l.space_name} · ${l.name}` }))}
						bind:value={list}
					/>
				</Field.Field>
				{#if chosen}
					<Badge variant="outline" class="h-9">
						{m.checkin_passed({ passed: chosen.passed, expected: chosen.expected })}
					</Badge>
					{#if chosen.duplicates}
						<Badge variant="destructive" class="h-9">
							{m.checkin_duplicates({ count: chosen.duplicates })}
						</Badge>
					{/if}
				{/if}
			</div>
			<form
				class="flex flex-wrap items-end gap-2"
				onsubmit={(e) => {
					e.preventDefault();
					scan(code);
				}}
			>
				<Field.Field class="w-64">
					<Field.FieldLabel for="booking-entry">{m.booking_entry_code()}</Field.FieldLabel>
					<Input
						id="booking-entry"
						class="font-mono uppercase"
						autocomplete="off"
						bind:value={code}
					/>
				</Field.Field>
				<Button type="submit" variant="outline" disabled={busy || !code.trim()}>
					{#if busy}<Spinner data-icon="inline-start" />{/if}
					{m.booking_entry_check()}
				</Button>
				<QrCamera onscan={scan} {busy} />
			</form>
			{#if result}<ScanResult {result} />{/if}
			{#if error}<ErrorAlert message={error} />{/if}
		{/if}
	</Card.Content>
</Card.Root>

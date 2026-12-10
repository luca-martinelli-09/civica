<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import ArrowLeftRightIcon from '@lucide/svelte/icons/arrow-left-right';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as RadioGroup from '#lib/components/ui/radio-group/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { countryName } from '#lib/countries.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { columnLabel } from '#lib/person-columns.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	type Person = Schemas['Person'];
	type Field = keyof Schemas['PersonInput'];
	const fields: Field[] = [
		'first_name',
		'last_name',
		'tax_code',
		'birth_date',
		'sex',
		'birth_place',
		'birth_country',
		'citizenship',
		'email',
		'phone',
		'street',
		'postal_code',
		'city',
		'province',
		'country'
	];

	// svelte-ignore state_referenced_locally
	let kept = $state<Person>(data.first);
	// svelte-ignore state_referenced_locally
	let merged = $state<Person>(data.second);
	let picks = $state<Record<string, 'kept' | 'merged'>>({});
	let pending = $state(false);
	let error = $state<string | null>(null);

	const show = (p: Person, f: Field) => {
		const v = p[f as keyof Person] as string | null | undefined;
		if (!v) return '—';
		if (f === 'birth_date') return new Date(v).toLocaleDateString(getLocale());
		return ['birth_country', 'citizenship', 'country'].includes(f) ? countryName(v) : v;
	};
	const label = (f: Field) =>
		({ birth_country: m.person_birth_country(), sex: m.person_sex() })[f as string] ??
		columnLabel(f);
	/** Solo i campi diversi chiedono una scelta; il predefinito è la scheda che resta, se piena. */
	const differing = $derived(
		fields.filter((f) => (kept[f as keyof Person] ?? null) !== (merged[f as keyof Person] ?? null))
	);
	const pick = (f: Field) => picks[f] ?? (kept[f as keyof Person] == null ? 'merged' : 'kept');

	function swap() {
		[kept, merged] = [merged, kept];
		picks = {};
	}

	async function submit() {
		pending = true;
		error = null;
		try {
			await api('/persons/merge', {
				method: 'POST',
				body: {
					kept_id: kept.id,
					merged_id: merged.id,
					fields: Object.fromEntries(differing.map((f) => [f, pick(f)]))
				} satisfies Schemas['MergeRequest']
			});
			await goto(resolve('/(app)/persone/[id]', { id: kept.id }));
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			pending = false;
		}
	}
</script>

<svelte:head>
	<title>{m.merge_title()} · {m.app_name()}</title>
</svelte:head>

<header class="flex flex-col gap-1">
	<h1 class="text-2xl leading-tight font-semibold tracking-tight">{m.merge_title()}</h1>
	<p class="max-w-3xl text-sm text-muted-foreground">{m.merge_description()}</p>
</header>

{#if error}<div class="max-w-4xl"><ErrorAlert message={error} /></div>{/if}

<Card.Root class="max-w-4xl">
	<Card.Content class="flex flex-col gap-1 overflow-x-auto">
		<div class="grid grid-cols-[minmax(7rem,auto)_1fr_1fr] items-center gap-x-4 gap-y-2 text-sm">
			<span></span>
			<div class="flex flex-col">
				<span class="text-xs text-muted-foreground uppercase">{m.merge_kept()}</span>
				<span class="font-medium">{kept.first_name} {kept.last_name}</span>
			</div>
			<div class="flex items-start justify-between gap-2">
				<div class="flex flex-col">
					<span class="text-xs text-muted-foreground uppercase">{m.merge_merged()}</span>
					<span class="font-medium">{merged.first_name} {merged.last_name}</span>
				</div>
				<Button variant="ghost" size="icon" aria-label={m.merge_swap()} onclick={swap}>
					<ArrowLeftRightIcon />
				</Button>
			</div>
			{#each fields as f (f)}
				<span class="text-muted-foreground">{label(f)}</span>
				{#if differing.includes(f)}
					<RadioGroup.Root
						value={pick(f)}
						onValueChange={(v) => (picks[f] = v as 'kept' | 'merged')}
						class="col-span-2 grid grid-cols-2 gap-4"
						aria-label={label(f)}
					>
						{#each ['kept', 'merged'] as const as side (side)}
							<label class="flex items-center gap-2">
								<RadioGroup.Item value={side} />
								<span class="break-all">{show(side === 'kept' ? kept : merged, f)}</span>
							</label>
						{/each}
					</RadioGroup.Root>
				{:else}
					<span class="col-span-2 break-all">{show(kept, f)}</span>
				{/if}
			{/each}
		</div>
	</Card.Content>
	<Card.Footer class="flex flex-col items-start gap-2">
		<p class="text-sm text-muted-foreground">{m.merge_links()}</p>
		<Button disabled={pending} onclick={submit}>
			{#if pending}<Spinner data-icon="inline-start" />{/if}
			{m.merge_confirm()}
		</Button>
	</Card.Footer>
</Card.Root>

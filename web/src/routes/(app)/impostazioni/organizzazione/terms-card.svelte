<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { invalidateAll } from '$app/navigation';
	import RotateCcwIcon from '@lucide/svelte/icons/rotate-ccw';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { defaultTerms, term, type Term } from '#lib/terms.js';

	let { labels, units }: { labels: Schemas['TermLabel'][]; units: Schemas['Unit'][] } = $props();

	/** Ambito modificato: '' = tutto l'ente. */
	let scope = $state('');
	let error = $state<string | null>(null);
	let saved = $state<string | null>(null);
	const keys = Object.keys(defaultTerms) as Term[];

	/** Valori del modulo per l'ambito scelto; vuoti dove l'ambito eredita. */
	function own(key: Term) {
		const l = labels.find((x) => x.term === key && (x.section_id ?? '') === scope);
		return { singular: l?.singular ?? '', plural: l?.plural ?? '' };
	}
	let values = $derived(
		Object.fromEntries(keys.map((k) => [k, own(k)])) as Record<
			Term,
			{ singular: string; plural: string }
		>
	);

	// da quale livello viene ogni termine nell'ambito scelto (risolutore del backend)
	let resolved = $state<Schemas['ResolvedTerm'][]>([]);
	$effect(() => {
		const query = scope ? `?section_id=${scope}` : '';
		void labels;
		api<Schemas['ResolvedTerm'][]>(`/terms/resolved${query}`)
			.then((r) => (resolved = r))
			.catch((e) => {
				resolved = [];
				error = e instanceof ApiError ? e.message : m.error_internal();
			});
	});
	const origin = (key: Term) => {
		const r = resolved.find((x) => x.term === key);
		if (!r?.origin) return m.terms_from_default();
		return r.own ? m.terms_own() : m.terms_from({ name: r.origin.name });
	};
	const isOwn = (key: Term) => resolved.find((x) => x.term === key)?.own ?? false;

	const put = async (key: Term, singular: string, plural: string) => {
		await api('/terms', {
			method: 'PUT',
			body: {
				section_id: scope || null,
				term: key,
				singular,
				plural
			} satisfies Schemas['TermInput']
		});
		saved = key;
		await invalidateAll();
	};
	async function save(key: Term, singular: string, plural: string) {
		error = null;
		try {
			await put(key, singular, plural);
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	let confirmation = $state<Confirmation | null>(null);
	const restore = (key: Term) =>
		(confirmation = {
			title: m.terms_restore({ term: defaultTerms[key]()[0] }),
			action: m.confirm_yes(),
			run: () => put(key, '', '')
		});

	/** Cosa si vede se il campo resta vuoto: il termine dell'ente o quello predefinito. */
	const inherited = (key: Term, plural: boolean) =>
		scope ? term(labels, key, { plural }) : defaultTerms[key]()[plural ? 1 : 0];
</script>

<PageSection title={m.terms_title()}>
	{#snippet description()}{m.terms_description()}{/snippet}
	<div class="flex flex-col gap-4">
		{#if error}<ErrorAlert message={error} />{/if}
		<Field.Field>
			<Field.FieldLabel for="terms-scope">{m.terms_scope()}</Field.FieldLabel>
			<Choice
				id="terms-scope"
				class="w-full sm:w-80"
				items={[
					{ value: '', label: m.access_whole_tenant() },
					...units.map((u) => ({ value: u.id, label: u.name }))
				]}
				bind:value={scope}
			/>
		</Field.Field>
		<!-- sul telefono il nome sta sopra i due campi, che così hanno tutta la larghezza -->
		<div
			class="grid grid-cols-[1fr_1fr_auto_auto] items-center gap-2 text-sm sm:grid-cols-[minmax(6rem,auto)_1fr_1fr_auto_auto]"
		>
			<span class="hidden sm:block"></span>
			<span class="text-xs text-muted-foreground">{m.terms_singular()}</span>
			<span class="text-xs text-muted-foreground">{m.terms_plural()}</span>
			<span></span>
			<span></span>
			{#each keys as key (key + scope)}
				{@const v = values[key]}
				<span class="col-span-full flex flex-col pt-2 sm:col-span-1 sm:pt-0">
					<span class="text-muted-foreground">{defaultTerms[key]()[0]}</span>
					<span class="text-xs text-muted-foreground/80">{origin(key)}</span>
				</span>
				<Input
					aria-label={`${defaultTerms[key]()[0]} · ${m.terms_singular()}`}
					placeholder={inherited(key, false)}
					bind:value={v.singular}
				/>
				<Input
					aria-label={`${defaultTerms[key]()[0]} · ${m.terms_plural()}`}
					placeholder={inherited(key, true)}
					bind:value={v.plural}
				/>
				<Button variant="ghost" size="sm" onclick={() => save(key, v.singular, v.plural)}>
					{saved === key ? m.terms_saved() : m.save()}
				</Button>
				{#if isOwn(key)}
					<Button
						variant="ghost"
						size="icon"
						aria-label={m.terms_restore({ term: defaultTerms[key]()[0] })}
						onclick={() => restore(key)}
					>
						<RotateCcwIcon />
					</Button>
				{:else}
					<span></span>
				{/if}
			{/each}
		</div>
		<p class="text-xs text-muted-foreground">{m.terms_hint()}</p>
	</div>
</PageSection>

<ConfirmDialog bind:confirmation />

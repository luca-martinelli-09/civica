<script lang="ts">
	import { resolve } from '$app/paths';
	import PageSection from '#lib/components/app/page-section.svelte';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';

	let { structure }: { structure: Schemas['Structure'] } = $props();

	const formName = (code: string) =>
		structure.legal_forms.find((f) => f.code === code)?.name ?? code;
	const registries = [
		['sport_registry', m.registry_sport],
		['runts', m.registry_runts],
		['regional_music_schools', m.registry_music_schools],
		['pa_recognition', m.registry_pa]
	] as const;
	const registryName = (code: string) => registries.find(([c]) => c === code)?.[1]() ?? code;
	// la modifica è sulla pagina entita/[id]
	const href = (id: string) => resolve('/(app)/impostazioni/organizzazione/entita/[id]', { id });

	// Stripe: si apre l'onboarding di Stripe, che poi riporta qui
	let stripeError = $state<string | null>(null);
	async function connectStripe(entity: string) {
		stripeError = null;
		try {
			const link = await api<Schemas['StripeLink']>(`/legal-entities/${entity}/stripe-onboarding`, {
				method: 'POST'
			});
			window.location.assign(link.url);
		} catch (e) {
			stripeError =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		}
	}
</script>

<PageSection title={m.org_entities()}>
	{#snippet description()}{m.org_entities_description()}{/snippet}
	{#if structure.legal_entities.length === 0}
		<p class="text-sm text-muted-foreground">{m.org_entities_empty()}</p>
	{:else}
		<ul class="flex flex-col divide-y rounded-md border">
			{#each structure.legal_entities as entity (entity.id)}
				<li class="flex items-center gap-3 px-3 py-2">
					<div class="flex min-w-0 flex-1 flex-col gap-1">
						<span class="truncate font-medium">{entity.name}</span>
						<div class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
							<Badge variant="secondary">{formName(entity.legal_form)}</Badge>
							{#if entity.ets_branch}<Badge variant="outline">{m.org_ets_branch()}</Badge>{/if}
							{#each entity.registrations as r (r.registry + r.number)}
								<Badge variant="outline">{registryName(r.registry)} {r.number}</Badge>
							{/each}
							<span class="font-mono">{entity.tax_code}</span>
							{#if entity.stripe_charges_enabled}
								<Badge variant="outline">{m.org_stripe_ready()}</Badge>
							{/if}
						</div>
					</div>
					{#if !entity.stripe_charges_enabled}
						<Button variant="outline" size="sm" onclick={() => connectStripe(entity.id)}>
							{entity.stripe_charges_enabled === false
								? m.org_stripe_resume()
								: m.org_stripe_connect()}
						</Button>
					{/if}
					<Button
						variant="ghost"
						size="icon"
						aria-label={m.org_edit({ name: entity.name })}
						href={href(entity.id)}
					>
						<PencilIcon />
					</Button>
				</li>
			{/each}
		</ul>
	{/if}
	{#if stripeError}<ErrorAlert message={stripeError} />{/if}
	<div class="flex flex-wrap items-center gap-2">
		<Button variant="outline" href={href('nuovo')}>
			<PlusIcon data-icon="inline-start" />
			{m.org_entity_new()}
		</Button>
	</div>
</PageSection>

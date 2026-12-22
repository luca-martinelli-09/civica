<script lang="ts">
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import AreaLevels from '#lib/components/app/area-levels.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { today } from '#lib/format.js';
	import { AREAS, type Level } from '#lib/oauth-areas.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Nuova chiave dell'API; la chiave intera si mostra qui, una volta sola. */
	let { data }: PageProps = $props();

	const all = (level: Level) => Object.fromEntries(AREAS.map((a) => [a, level]));
	let form = $state({
		name: '',
		description: '',
		levels: { ...all('none'), activities: 'read' } as Record<string, Level>,
		expires: '',
		ips: ''
	});
	// con un'area in scrittura la scadenza è obbligatoria, entro un anno
	const writes = $derived(Object.values(form.levels).includes('write'));
	const yearFromNow = () => new Date(Date.now() + 365 * 86_400_000).toISOString().slice(0, 10);
	let token = $state<string | null>(null);
	const crumbs = [{ label: m.apikey_title(), href: resolve('/(app)/impostazioni/api') }];

	async function create() {
		const created = await api<Schemas['CreatedApiKey']>('/api-keys', {
			method: 'POST',
			body: {
				name: form.name,
				description: form.description || null,
				levels: form.levels,
				// vale fino alla fine del giorno scelto, nell'ora di chi la crea
				expires_at: form.expires ? new Date(`${form.expires}T23:59:59`).toISOString() : null,
				allowed_ips: form.ips.split('\n').filter((ip) => ip.trim())
			} satisfies Schemas['ApiKeyInput']
		});
		token = created.token;
	}
</script>

<svelte:head><title>{m.apikey_new()} · {data.site.name}</title></svelte:head>

{#if token}
	<PageHeader title={m.apikey_created()} {crumbs} />
	<Alert.Root>
		<Alert.Title>{m.apikey_token_title()}</Alert.Title>
		<Alert.Description>
			<p>{m.apikey_token_hint()}</p>
			<code class="mt-1 block font-mono text-xs break-all">{token}</code>
			<code class="mt-2 block font-mono text-xs break-all text-muted-foreground"
				>curl -H "Authorization: Bearer {token.slice(0, 12)}…" {location.origin}/api/v1/enrollments</code
			>
		</Alert.Description>
	</Alert.Root>
	<div>
		<Button href={resolve('/(app)/impostazioni/api')}>{m.apikey_back()}</Button>
	</div>
{:else}
	<FormPage
		value={form}
		title={m.apikey_new()}
		description={m.apikey_new_hint()}
		{crumbs}
		cancelHref={resolve('/(app)/impostazioni/api')}
		submitLabel={m.apikey_create()}
		doneMessage={m.apikey_created()}
		onsubmit={create}
	>
		<FormSection title={m.apikey_section_key()}>
			<Field.Field>
				<Field.FieldLabel for="ak-name">{m.apikey_name()}</Field.FieldLabel>
				<Input id="ak-name" name="name" required bind:value={form.name} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="ak-description">{m.apikey_description_label()}</Field.FieldLabel>
				<Input id="ak-description" name="description" bind:value={form.description} />
			</Field.Field>
			<Field.FieldSet class="md:col-span-2">
				<Field.FieldLegend variant="label">{m.oauth_areas()}</Field.FieldLegend>
				<div class="flex flex-wrap items-center justify-between gap-2">
					<Field.FieldDescription class="min-w-0 flex-1"
						>{m.apikey_levels_hint()}</Field.FieldDescription
					>
					<span class="flex gap-1">
						<Button size="sm" variant="outline" onclick={() => (form.levels = all('read'))}>
							{m.oauth_preset_read()}
						</Button>
						<Button size="sm" variant="outline" onclick={() => (form.levels = all('none'))}>
							{m.oauth_level_none()}
						</Button>
					</span>
				</div>
				<AreaLevels areas={AREAS} bind:levels={form.levels} canWrite={data.canWrite} hints />
				{#if !data.canWrite}
					<Field.FieldDescription>{m.apikey_write_admin_only()}</Field.FieldDescription>
				{/if}
			</Field.FieldSet>
		</FormSection>
		<FormSection title={m.apikey_section_limits()}>
			<Field.Field>
				<Field.FieldLabel for="ak-expires">{m.apikey_expires()}</Field.FieldLabel>
				<DatePicker
					id="ak-expires"
					name="expires_at"
					min={today()}
					max={writes ? yearFromNow() : undefined}
					required={writes}
					bind:value={form.expires}
				/>
				<Field.FieldDescription>
					{writes ? m.apikey_expires_required() : m.apikey_expires_hint()}
				</Field.FieldDescription>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="ak-ips">{m.apikey_ips()}</Field.FieldLabel>
				<Textarea
					id="ak-ips"
					name="allowed_ips"
					class="font-mono"
					rows={3}
					placeholder="203.0.113.0/24"
					bind:value={form.ips}
				/>
				<Field.FieldDescription>{m.apikey_ips_hint()}</Field.FieldDescription>
			</Field.Field>
		</FormSection>
	</FormPage>
{/if}

<script lang="ts">
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FormActions from '#lib/components/app/form-actions.svelte';
	import FormLayout from '#lib/components/app/form-layout.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as RadioGroup from '#lib/components/ui/radio-group/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { permissionAreas, permissionLabel, reachHint, reachLabel } from '#lib/permissions.js';
	import { slug } from '#lib/slug.js';
	import type { PageProps } from './$types';

	/**
	 * Un ruolo: nome, cosa vede (tutto l'ente, una sezione, un gruppo, le persone che segue), i permessi
	 * per area e chi lo ha. Un ruolo limitato ha solo i permessi sulle persone.
	 */
	let { data }: PageProps = $props();

	const role = $derived(data.detail?.role ?? null);
	const system = $derived(role?.is_system ?? false);
	const blank = (): Schemas['RoleInput'] => ({ key: '', name: '', reach: 'all', permissions: [] });
	let form = $state(blank());
	let keyTouched = $state(false);
	$effect.pre(() => {
		form = role
			? { key: role.key, name: role.name, reach: role.reach, permissions: [...role.permissions] }
			: blank();
		keyTouched = !!role;
	});

	const areas = $derived(permissionAreas(data.roles.permissions));
	const allowed = (p: string) => form.reach === 'all' || data.roles.limited_permissions.includes(p);
	const toggle = (p: string, on: boolean) =>
		(form.permissions = on ? [...form.permissions, p] : form.permissions.filter((x) => x !== p));

	let saving = $state(false);
	let saved = $state(false);
	let error = $state<string | null>(null);
	async function save(event: SubmitEvent) {
		event.preventDefault();
		saving = true;
		saved = false;
		error = null;
		const body = { ...form, permissions: form.permissions.filter(allowed) };
		try {
			if (role) {
				await api(`/roles/${role.id}`, { method: 'PUT', body });
				await invalidateAll();
				saved = true;
			} else {
				const made = await api<Schemas['RoleSaved']>('/roles', { method: 'POST', body });
				await goto(resolve('/(app)/impostazioni/ruoli/[id]', { id: made.id }));
			}
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			saving = false;
		}
	}

	const crumbs = [
		{ label: m.nav_settings(), href: resolve('/(app)/impostazioni/organizzazione') },
		{ label: m.nav_roles(), href: resolve('/(app)/impostazioni/ruoli') }
	];

	type Holder = NonNullable<PageProps['data']['detail']>['holders'][number];
	const columns: Column<Holder>[] = [
		{ label: m.org_name(), cell: personCell, primary: true },
		{ label: m.role_holder_scope(), cell: scopeCell, has: (h) => !!h.scope_name },
		{ label: m.role_holder_period(), cell: periodCell }
	];
</script>

{#snippet personCell(h: Holder)}
	<a
		class="font-medium underline-offset-2 hover:underline"
		href={resolve('/(app)/persone/[id]', { id: h.person_id })}>{h.person_name}</a
	>
{/snippet}
{#snippet scopeCell(h: Holder)}
	{#if h.scope_name}<Badge variant="secondary">{h.scope_name}</Badge>{:else}—{/if}
{/snippet}
{#snippet periodCell(h: Holder)}
	{h.valid_to
		? m.access_period({ from: date(h.valid_from), to: date(h.valid_to) })
		: m.access_since({ from: date(h.valid_from) })}
	{#if h.note}· {h.note}{/if}
{/snippet}

<svelte:head>
	<title>{role?.name ?? m.roles_new()} · {m.app_name()}</title>
</svelte:head>

<FormLayout
	title={role?.name ?? m.roles_new()}
	description={system ? m.role_system_hint() : undefined}
	{crumbs}
>
	{#if !system}
		<form class="flex flex-col gap-6" onsubmit={save}>
			{#if error}<ErrorAlert message={error} />{/if}

			<FormSection title={m.role_identity()}>
				<Field.Field>
					<Field.FieldLabel for="role-name">{m.org_name()}</Field.FieldLabel>
					<Input
						id="role-name"
						required
						bind:value={form.name}
						oninput={() => !keyTouched && (form.key = slug(form.name))}
					/>
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="role-key">{m.org_code()}</Field.FieldLabel>
					<Input
						id="role-key"
						class="font-mono"
						required
						bind:value={form.key}
						oninput={() => (keyTouched = true)}
					/>
				</Field.Field>
			</FormSection>

			<FormSection title={m.role_reach()} description={m.role_reach_common_hint()} columns={1}>
				<RadioGroup.Root bind:value={form.reach} aria-label={m.role_reach()} class="gap-2">
					{#each Object.keys(reachLabel) as value (value)}
						<label
							class="flex items-start gap-3 rounded-md border p-3 has-data-[state=checked]:border-primary"
						>
							<RadioGroup.Item {value} class="mt-0.5" />
							<span class="flex flex-col gap-0.5">
								<span class="font-medium">{reachLabel[value]()}</span>
								<span class="text-sm text-muted-foreground">{reachHint[value]()}</span>
							</span>
						</label>
					{/each}
				</RadioGroup.Root>
			</FormSection>

			<FormSection
				title={m.roles_permissions()}
				description={form.reach !== 'all' ? m.role_limited_permissions_hint() : undefined}
			>
				{#each areas as area (area.label)}
					<Field.FieldSet>
						<Field.FieldLegend variant="label">{area.label}</Field.FieldLegend>
						<Field.FieldGroup class="gap-3">
							{#each area.permissions as permission (permission)}
								<Field.Field
									orientation="horizontal"
									data-disabled={!allowed(permission) || undefined}
								>
									<Checkbox
										id="perm-{permission}"
										disabled={!allowed(permission)}
										checked={allowed(permission) && form.permissions.includes(permission)}
										onCheckedChange={(on) => toggle(permission, on)}
									/>
									<Field.FieldLabel for="perm-{permission}" class="font-normal">
										{permissionLabel(permission)}
									</Field.FieldLabel>
								</Field.Field>
							{/each}
						</Field.FieldGroup>
					</Field.FieldSet>
				{/each}
			</FormSection>

			<FormActions pending={saving} cancelHref={resolve('/(app)/impostazioni/ruoli')}>
				{#snippet extra()}
					{#if saved}<span class="text-sm text-muted-foreground">{m.role_saved()}</span>{/if}
				{/snippet}
			</FormActions>
		</form>
	{/if}

	{#if data.detail}
		<FormSection title={m.role_holders_title()} description={m.role_holders_hint()} columns={1}>
			<DataTable
				rows={data.detail.holders}
				key={(h) => h.id}
				label={m.role_holders_title()}
				{columns}
				empty={{ title: m.role_holders_none() }}
			/>
		</FormSection>
	{/if}
</FormLayout>

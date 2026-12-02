<script lang="ts">
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as RadioGroup from '#lib/components/ui/radio-group/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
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

	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
</script>

<svelte:head>
	<title>{role?.name ?? m.roles_new()} · {m.app_name()}</title>
</svelte:head>

<form class="flex flex-col gap-6" onsubmit={save}>
	<header class="flex flex-wrap items-end justify-between gap-3">
		<div class="flex flex-col gap-1">
			<a
				class="text-sm text-muted-foreground underline-offset-2 hover:underline"
				href={resolve('/(app)/impostazioni/ruoli')}>{m.nav_roles()}</a
			>
			<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">
				{role?.name ?? m.roles_new()}
			</h1>
			{#if system}<p class="text-muted-foreground">{m.role_system_hint()}</p>{/if}
		</div>
		{#if !system}
			<div class="flex items-center gap-3">
				{#if saved}<span class="text-sm text-muted-foreground">{m.role_saved()}</span>{/if}
				<Button type="submit" disabled={saving}>
					{#if saving}<Spinner data-icon="inline-start" />{/if}
					{m.save()}
				</Button>
			</div>
		{/if}
	</header>

	{#if error}<div class="max-w-4xl"><ErrorAlert message={error} /></div>{/if}

	{#if !system}
		<div class="grid max-w-4xl gap-6 lg:grid-cols-2">
			<Card.Root>
				<Card.Header><Card.Title><h2>{m.role_identity()}</h2></Card.Title></Card.Header>
				<Card.Content>
					<Field.FieldGroup>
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
					</Field.FieldGroup>
				</Card.Content>
			</Card.Root>

			<Card.Root>
				<Card.Header>
					<Card.Title><h2>{m.role_reach()}</h2></Card.Title>
					<Card.Description>{m.role_reach_common_hint()}</Card.Description>
				</Card.Header>
				<Card.Content>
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
				</Card.Content>
			</Card.Root>
		</div>

		<Card.Root class="max-w-4xl">
			<Card.Header>
				<Card.Title><h2>{m.roles_permissions()}</h2></Card.Title>
				{#if form.reach !== 'all'}
					<Card.Description>{m.role_limited_permissions_hint()}</Card.Description>
				{/if}
			</Card.Header>
			<Card.Content class="grid gap-6 sm:grid-cols-2">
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
			</Card.Content>
		</Card.Root>
	{/if}

	{#if data.detail}
		<Card.Root class="max-w-4xl">
			<Card.Header>
				<Card.Title><h2>{m.role_holders_title()}</h2></Card.Title>
				<Card.Description>{m.role_holders_hint()}</Card.Description>
			</Card.Header>
			<Card.Content>
				{#if data.detail.holders.length === 0}
					<p class="text-sm text-muted-foreground">{m.role_holders_none()}</p>
				{:else}
					<ul class="flex flex-col divide-y rounded-md border">
						{#each data.detail.holders as h (h.id)}
							<li class="flex flex-wrap items-center gap-x-3 gap-y-1 px-3 py-2">
								<a
									class="font-medium underline-offset-2 hover:underline"
									href={resolve('/(app)/persone/[id]', { id: h.person_id })}>{h.person_name}</a
								>
								{#if h.scope_name}<Badge variant="secondary">{h.scope_name}</Badge>{/if}
								<span class="text-xs text-muted-foreground">
									{h.valid_to
										? m.access_period({ from: date(h.valid_from), to: date(h.valid_to) })
										: m.access_since({ from: date(h.valid_from) })}
									{#if h.note}· {h.note}{/if}
								</span>
							</li>
						{/each}
					</ul>
				{/if}
			</Card.Content>
		</Card.Root>
	{/if}
</form>

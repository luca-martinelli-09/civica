<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Quali ruoli del gestionale dà ogni carica, fino a fine mandato (es. il presidente amministra). */
	let {
		open = $bindable(false),
		offices,
		roles
	}: { open?: boolean; offices: Schemas['OfficeRole'][]; roles: Schemas['Role'][] } = $props();

	let grants = $state<Record<string, string[]>>({});
	$effect(() => {
		if (open) grants = Object.fromEntries(offices.map((o) => [o.code, [...o.grants_roles]]));
	});
	const toggle = (office: string, role: string, on: boolean) =>
		(grants[office] = on
			? [...(grants[office] ?? []), role]
			: (grants[office] ?? []).filter((r) => r !== role));
	const save = async () => {
		for (const o of offices) {
			const next = grants[o.code] ?? [];
			if (next.join() === o.grants_roles.join()) continue;
			await api(`/governance/office-roles/${o.code}/grants`, {
				method: 'PUT',
				body: { roles: next } satisfies Schemas['OfficeGrants']
			});
		}
	};
</script>

<FormDialog bind:open title={m.gov_grants()} description={m.gov_grants_hint()} onsubmit={save}>
	<Field.FieldGroup>
		{#each offices as o (o.code)}
			<Field.FieldSet>
				<Field.FieldLegend>{o.label}</Field.FieldLegend>
				<div class="flex flex-wrap gap-x-4">
					{#each roles as r (r.key)}
						<label class="flex min-h-11 items-center gap-2 text-sm">
							<Checkbox
								checked={(grants[o.code] ?? []).includes(r.key)}
								onCheckedChange={(on) => toggle(o.code, r.key, !!on)}
							/>
							{r.name}
						</label>
					{/each}
				</div>
			</Field.FieldSet>
		{/each}
	</Field.FieldGroup>
</FormDialog>

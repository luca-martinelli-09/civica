<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Webhook in entrata: link segreti che un dispositivo chiama (un lettore QR o NFC
	 * all'ingresso) per far passare una prenotazione da una lista. Il link si vede una volta sola.
	 */
	let { hooks, lists }: { hooks: Schemas['InboundHook'][]; lists: Schemas['CheckinList'][] } =
		$props();

	let open = $state(false);
	let form = $state({ name: '', list: '' });
	let created = $state<string | null>(null);
	let error = $state<string | null>(null);
	const when = (d: string) =>
		new Date(d).toLocaleString(getLocale(), { dateStyle: 'short', timeStyle: 'short' });
	const fail = (e: unknown) =>
		(error =
			e instanceof ApiError
				? [e.message, e.detail].filter(Boolean).join(' · ')
				: m.error_internal());

	function add() {
		form = { name: '', list: lists[0]?.id ?? '' };
		open = true;
	}
	async function save() {
		const made = await api<Schemas['NewInboundHook']>('/inbound-hooks', {
			method: 'POST',
			body: {
				name: form.name,
				action: 'checkin',
				checkin_list_id: form.list
			} satisfies Schemas['InboundHookInput']
		});
		created = made.url;
	}
	async function toggle(h: Schemas['InboundHook'], active: boolean) {
		error = null;
		try {
			await api(`/inbound-hooks/${h.id}`, {
				method: 'PUT',
				body: { active } satisfies Schemas['InboundHookActive']
			});
			await invalidateAll();
		} catch (e) {
			fail(e);
		}
	}
	// conferma nella finestra: l'errore resta lì, la finestra si chiude solo a cosa fatta
	let removing = $state<Schemas['InboundHook'] | null>(null);
	let removeOpen = $state(false);
	function remove(x: Schemas['InboundHook']) {
		removing = x;
		removeOpen = true;
	}
	const confirmRemove = () => api(`/inbound-hooks/${removing!.id}`, { method: 'DELETE' });
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.inbound_title()}</h2></Card.Title>
		<Card.Description>{m.inbound_description()}</Card.Description>
		<Card.Action>
			<Button variant="outline" size="sm" disabled={!lists.length} onclick={add}>
				<PlusIcon data-icon="inline-start" />
				{m.inbound_new()}
			</Button>
		</Card.Action>
	</Card.Header>
	<Card.Content class="flex flex-col gap-3">
		{#if created}
			<Alert.Root>
				<Alert.Title>{m.inbound_created()}</Alert.Title>
				<Alert.Description class="flex flex-col gap-2">
					<Input readonly class="font-mono text-xs" value={created} />
					<span>{m.inbound_created_hint({ url: `${created}?code=…` })}</span>
				</Alert.Description>
			</Alert.Root>
		{/if}
		{#if !lists.length}
			<p class="text-sm text-muted-foreground">{m.inbound_no_lists()}</p>
		{:else if hooks.length === 0}
			<p class="text-sm text-muted-foreground">{m.inbound_none()}</p>
		{:else}
			<Table.Root>
				<Table.Header>
					<Table.Row>
						<Table.Head>{m.org_name()}</Table.Head>
						<Table.Head>{m.inbound_action()}</Table.Head>
						<Table.Head>{m.inbound_uses()}</Table.Head>
						<Table.Head>{m.wh_active()}</Table.Head>
						<Table.Head><span class="sr-only">{m.widget_actions()}</span></Table.Head>
					</Table.Row>
				</Table.Header>
				<Table.Body>
					{#each hooks as h (h.id)}
						<Table.Row>
							<Table.Cell>{h.name}</Table.Cell>
							<Table.Cell>{m.inbound_checkin({ list: h.target ?? '' })}</Table.Cell>
							<Table.Cell class="text-muted-foreground">
								{h.uses}{h.last_used_at ? ` · ${when(h.last_used_at)}` : ''}
							</Table.Cell>
							<Table.Cell>
								<Switch
									aria-label={m.wh_active()}
									checked={h.active}
									onCheckedChange={(on) => toggle(h, on)}
								/>
							</Table.Cell>
							<Table.Cell class="text-right">
								<Button variant="ghost" size="sm" onclick={() => remove(h)}>
									{m.widget_remove()}
								</Button>
							</Table.Cell>
						</Table.Row>
					{/each}
				</Table.Body>
			</Table.Root>
		{/if}
		{#if error}<ErrorAlert message={error} />{/if}
	</Card.Content>
</Card.Root>

<FormDialog bind:open title={m.inbound_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="in-name">{m.org_name()}</Field.FieldLabel>
			<Input id="in-name" required placeholder={m.inbound_name_example()} bind:value={form.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="in-list">{m.checkin_list()}</Field.FieldLabel>
			<Choice
				id="in-list"
				items={lists.map((l) => ({ value: l.id, label: `${l.space_name} · ${l.name}` }))}
				bind:value={form.list}
			/>
			<Field.FieldDescription>{m.inbound_list_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={removeOpen}
	title={removing ? m.inbound_remove_confirm({ name: removing.name }) : ''}
	submitLabel={m.widget_remove()}
	destructive
	onsubmit={confirmRemove}
/>

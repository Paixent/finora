<!-- Konto anlegen oder bearbeiten, Kontostand korrigieren, löschen. -->
<script lang="ts">
  import { api } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import { accountKinds, formatIban, moneyInput, parseMoney, refreshAccounts } from '$lib/ledger.svelte';
  import type { Account, AccountInput, AccountKind } from '$lib/types';
  import Dialog from '../Dialog.svelte';
  import InfoTip from '../InfoTip.svelte';

  let {
    open = $bindable(false),
    account = null,
    preset = null,
    onsaved
  }: {
    open?: boolean;
    account?: Account | null;
    /** Vorbelegung für ein neues Konto (z. B. aus dem Import) */
    preset?: Partial<AccountInput> | null;
    onsaved?: (a: Account) => void;
  } = $props();

  let name = $state('');
  let kind = $state<AccountKind>('giro');
  let institution = $state('');
  let iban = $state('');
  let balanceText = $state('');
  let overdraftText = $state('');
  let archived = $state(false);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let confirmDelete = $state(false);

  $effect(() => {
    if (!open) return;
    error = null;
    confirmDelete = false;
    name = account?.name ?? preset?.name ?? '';
    kind = account?.kind ?? preset?.kind ?? 'giro';
    institution = account?.institution ?? preset?.institution ?? '';
    iban = formatIban(account?.iban ?? preset?.iban ?? '');
    balanceText = account ? moneyInput(account.balance) : '';
    overdraftText = account?.overdraftLimit ? moneyInput(account.overdraftLimit) : '';
    archived = account?.archived ?? false;
  });

  async function save(e: SubmitEvent) {
    e.preventDefault();
    error = null;
    const balance = balanceText.trim() ? parseMoney(balanceText) : null;
    if (balanceText.trim() && balance === null) {
      error = t('errors.invalid.amount');
      return;
    }
    const overdraft = overdraftText.trim() ? parseMoney(overdraftText) : 0;
    if (overdraft === null) {
      error = t('errors.invalid.overdraft');
      return;
    }
    busy = true;
    try {
      let saved = await api.saveAccount({
        id: account?.id ?? null,
        name,
        kind,
        institution,
        iban,
        archived,
        openingBalance: account ? null : (balance ?? 0),
        overdraftLimit: kind === 'giro' ? Math.abs(overdraft) : 0
      });
      if (account && balance !== null && balance !== account.balance) {
        saved = await api.setAccountBalance(account.id, balance);
      }
      await refreshAccounts();
      onsaved?.(saved);
      open = false;
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  async function remove() {
    if (!account) return;
    busy = true;
    try {
      await api.deleteAccount(account.id);
      await refreshAccounts();
      open = false;
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:open title={account ? t('accounts.edit') : t('accounts.add')}>
  <form id="account-form" onsubmit={save}>
    <label class="field">
      <span>{t('accounts.field.name')}</span>
      <!-- svelte-ignore a11y_autofocus -->
      <input type="text" bind:value={name} required maxlength="80" placeholder={t('accounts.placeholder.name')} autofocus />
    </label>
    <div class="grid">
      <label class="field">
        <span>{t('accounts.field.kind')}</span>
        <select bind:value={kind}>
          {#each accountKinds as k}<option value={k}>{t(`accounts.kind.${k}`)}</option>{/each}
        </select>
      </label>
      <label class="field">
        <span>{t('accounts.field.institution')}</span>
        <input type="text" bind:value={institution} placeholder={t('accounts.placeholder.institution')} />
      </label>
    </div>
    {#if kind !== 'cash'}
      <div class="field">
        <span class="with-info">
          <label for="acc-iban">{t('accounts.field.iban')}</label>
          <InfoTip topic={t('accounts.field.iban')} text={t('accounts.field.iban.info')} />
        </span>
        <input id="acc-iban" type="text" bind:value={iban} placeholder="DE00 0000 0000 0000 0000 00" autocomplete="off" spellcheck="false" />
      </div>
    {/if}
    <div class="field">
      <span class="with-info">
        <label for="acc-balance">{t('accounts.field.balance')}</label>
        <InfoTip topic={t('accounts.field.balance')} text={account ? t('accounts.field.balance.infoEdit') : t('accounts.field.balance.info')} />
      </span>
      <input id="acc-balance" type="text" inputmode="decimal" bind:value={balanceText} placeholder="0,00" />
    </div>
    {#if kind === 'giro'}
      <div class="field">
        <span class="with-info">
          <label for="acc-overdraft">{t('accounts.field.overdraft')}</label>
          <InfoTip topic={t('accounts.field.overdraft')} text={t('accounts.field.overdraft.info')} />
        </span>
        <input id="acc-overdraft" type="text" inputmode="decimal" bind:value={overdraftText} placeholder={t('accounts.placeholder.overdraft')} />
      </div>
    {/if}
    {#if account}
      <label class="check">
        <input type="checkbox" bind:checked={archived} />
        <span>{t('accounts.field.archived')}<br /><small class="muted">{t('accounts.field.archived.hint')}</small></span>
      </label>
    {/if}
    {#if error}<p class="notice error" role="alert">{error}</p>{/if}
  </form>

  {#snippet footer()}
    {#if account}
      {#if confirmDelete}
        <span class="confirm">{t('accounts.delete.confirm', { count: account.transactionCount })}</span>
        <button class="btn" type="button" onclick={() => (confirmDelete = false)}>{t('common.cancel')}</button>
        <button class="btn danger" type="button" disabled={busy} onclick={remove}>{t('common.delete')}</button>
      {:else}
        <button class="btn ghost left" type="button" onclick={() => (confirmDelete = true)}>{t('common.delete')}</button>
      {/if}
    {/if}
    {#if !confirmDelete}
      <button class="btn" type="button" onclick={() => (open = false)}>{t('common.cancel')}</button>
      <button class="btn primary" type="submit" form="account-form" disabled={busy}>{t('common.save')}</button>
    {/if}
  {/snippet}
</Dialog>

<style>
  form {
    display: grid;
    gap: 14px;
  }

  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }

  .field {
    display: grid;
    gap: 5px;
    font-size: var(--text-s);
    font-weight: 560;
    color: var(--ink-2);
  }

  .field input,
  .field select {
    width: 100%;
    font-weight: 400;
    color: var(--ink);
  }

  .with-info {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .left {
    margin-right: auto;
    color: var(--danger);
  }

  .confirm {
    margin-right: auto;
    max-width: 52%;
    font-size: var(--text-s);
    color: var(--danger);
  }
</style>

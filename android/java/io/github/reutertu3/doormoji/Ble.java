package io.github.reutertu3.doormoji;

import android.annotation.SuppressLint;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothGatt;
import android.bluetooth.BluetoothGattCallback;
import android.bluetooth.BluetoothGattCharacteristic;
import android.bluetooth.BluetoothGattDescriptor;
import android.bluetooth.BluetoothGattService;
import android.bluetooth.BluetoothManager;
import android.bluetooth.BluetoothProfile;
import android.bluetooth.le.BluetoothLeScanner;
import android.bluetooth.le.ScanCallback;
import android.bluetooth.le.ScanFilter;
import android.bluetooth.le.ScanResult;
import android.bluetooth.le.ScanSettings;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelUuid;

import java.util.Collections;
import java.util.UUID;

/**
 * The GATT client for the DoorMoji (firmware: main/ble.c). It finds the display by its service, bonds (the display
 * shows a 6-digit code that Android asks for), and writes frames in pieces of MTU - 3 bytes with response: each
 * write waits for the one before, so nothing is lost. Results come back as notifications.
 */
@SuppressLint("MissingPermission") // MainActivity asks for the permissions before connect().
final class Ble {
    static final UUID SERVICE = UUID.fromString("d00e0001-5a1e-4b1d-9d3c-1d0bd7a1a001");
    static final UUID RX = UUID.fromString("d00e0002-5a1e-4b1d-9d3c-1d0bd7a1a001");
    static final UUID TX = UUID.fromString("d00e0003-5a1e-4b1d-9d3c-1d0bd7a1a001");
    static final UUID CCCD = UUID.fromString("00002902-0000-1000-8000-00805f9b34fb");
    private static final long SCAN_MS = 12000;

    private final Context context;
    private final Handler main = new Handler(Looper.getMainLooper());
    private BluetoothLeScanner scanner;
    private BluetoothGatt gatt;
    private BluetoothGattCharacteristic rx;
    private int mtu = 23;
    private byte[] out;
    private int offset;

    Ble(Context context) {
        this.context = context;
        IntentFilter f = new IntentFilter(BluetoothDevice.ACTION_BOND_STATE_CHANGED);
        if (Build.VERSION.SDK_INT >= 33) {
            context.registerReceiver(bondReceiver, f, Context.RECEIVER_EXPORTED);
        } else {
            context.registerReceiver(bondReceiver, f);
        }
    }

    private BluetoothAdapter adapter() {
        BluetoothManager m = (BluetoothManager) context.getSystemService(Context.BLUETOOTH_SERVICE);
        return m == null ? null : m.getAdapter();
    }

    void connect() {
        BluetoothAdapter a = adapter();
        if (a == null || !a.isEnabled()) {
            Native.bleError("Bluetooth is off. Switch it on and connect again.");
            return;
        }
        disconnect();
        scanner = a.getBluetoothLeScanner();
        if (scanner == null) {
            Native.bleError("Bluetooth is not ready.");
            return;
        }
        Native.bleState(1, "");
        ScanFilter filter = new ScanFilter.Builder().setServiceUuid(new ParcelUuid(SERVICE)).build();
        ScanSettings settings = new ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY).build();
        scanner.startScan(Collections.singletonList(filter), settings, scan);
        main.postDelayed(scanTimeout, SCAN_MS);
    }

    private final Runnable scanTimeout = () -> {
        stopScan();
        Native.bleState(0, "");
        Native.bleError("No DoorMoji found. Is it on and near?");
    };

    private void stopScan() {
        main.removeCallbacks(scanTimeout);
        if (scanner != null) {
            try {
                scanner.stopScan(scan);
            } catch (IllegalStateException ignored) {
                // Bluetooth went off.
            }
            scanner = null;
        }
    }

    private final ScanCallback scan = new ScanCallback() {
        @Override
        public void onScanResult(int type, ScanResult result) {
            if (scanner == null) return;
            stopScan();
            BluetoothDevice d = result.getDevice();
            Native.bleState(2, name(d));
            gatt = d.connectGatt(context, false, callback, BluetoothDevice.TRANSPORT_LE);
        }

        @Override
        public void onScanFailed(int error) {
            stopScan();
            Native.bleState(0, "");
            Native.bleError("Bluetooth scan failed (" + error + ").");
        }
    };

    private static String name(BluetoothDevice d) {
        String n = d.getName();
        return n != null ? n : d.getAddress();
    }

    void disconnect() {
        stopScan();
        out = null;
        if (gatt != null) {
            gatt.disconnect();
            gatt.close();
            gatt = null;
        }
        rx = null;
        Native.bleState(0, "");
    }

    void send(byte[] data) {
        if (gatt == null || rx == null) {
            Native.bleError("The DoorMoji is not connected.");
            return;
        }
        out = data;
        offset = 0;
        writeNext();
    }

    @SuppressWarnings("deprecation")
    private void writeNext() {
        if (out == null || gatt == null || rx == null) return;
        if (offset >= out.length) {
            out = null;
            return;
        }
        // ATT allows 512 bytes per value.
        int n = Math.min(Math.min(mtu - 3, 512), out.length - offset);
        byte[] chunk = new byte[n];
        System.arraycopy(out, offset, chunk, 0, n);
        boolean ok;
        if (Build.VERSION.SDK_INT >= 33) {
            ok = gatt.writeCharacteristic(rx, chunk, BluetoothGattCharacteristic.WRITE_TYPE_DEFAULT)
                    == BluetoothGatt.GATT_SUCCESS;
        } else {
            rx.setWriteType(BluetoothGattCharacteristic.WRITE_TYPE_DEFAULT);
            rx.setValue(chunk);
            ok = gatt.writeCharacteristic(rx);
        }
        if (!ok) {
            out = null;
            Native.bleError("Bluetooth write failed. Send again.");
            return;
        }
        offset += n;
    }

    /** Services after the bond: Android pairs at the first encrypted access, but some phones then drop it. */
    private void afterConnect(BluetoothGatt g) {
        BluetoothDevice d = g.getDevice();
        if (d.getBondState() == BluetoothDevice.BOND_BONDED) {
            g.discoverServices();
        } else {
            Native.bleState(3, name(d));
            if (d.getBondState() == BluetoothDevice.BOND_NONE) d.createBond();
        }
    }

    private final BroadcastReceiver bondReceiver = new BroadcastReceiver() {
        @Override
        @SuppressWarnings("deprecation")
        public void onReceive(Context c, Intent intent) {
            BluetoothDevice d = intent.getParcelableExtra(BluetoothDevice.EXTRA_DEVICE);
            if (gatt == null || d == null || !d.equals(gatt.getDevice())) return;
            int state = intent.getIntExtra(BluetoothDevice.EXTRA_BOND_STATE, BluetoothDevice.BOND_NONE);
            int before = intent.getIntExtra(BluetoothDevice.EXTRA_PREVIOUS_BOND_STATE, BluetoothDevice.BOND_NONE);
            if (state == BluetoothDevice.BOND_BONDED) {
                gatt.discoverServices();
            } else if (state == BluetoothDevice.BOND_NONE && before == BluetoothDevice.BOND_BONDING) {
                Native.bleError("Pairing failed. A new phone can pair in the first 2 minutes after the DoorMoji "
                        + "is switched on, or after Allow a new phone in its Settings.");
                main.post(Ble.this::disconnect);
            }
        }
    };

    private final BluetoothGattCallback callback = new BluetoothGattCallback() {
        @Override
        public void onConnectionStateChange(BluetoothGatt g, int status, int state) {
            if (state == BluetoothProfile.STATE_CONNECTED) {
                main.post(() -> afterConnect(g));
            } else if (state == BluetoothProfile.STATE_DISCONNECTED) {
                main.post(() -> {
                    if (gatt == g) {
                        g.close();
                        gatt = null;
                        rx = null;
                        out = null;
                        Native.bleState(0, "");
                    }
                });
            }
        }

        @Override
        public void onServicesDiscovered(BluetoothGatt g, int status) {
            BluetoothGattService s = g.getService(SERVICE);
            if (s == null || s.getCharacteristic(RX) == null || s.getCharacteristic(TX) == null) {
                Native.bleError("This device is not a DoorMoji.");
                main.post(Ble.this::disconnect);
                return;
            }
            g.requestMtu(517);
        }

        @Override
        @SuppressWarnings("deprecation")
        public void onMtuChanged(BluetoothGatt g, int newMtu, int status) {
            mtu = status == BluetoothGatt.GATT_SUCCESS ? newMtu : 23;
            g.requestConnectionPriority(BluetoothGatt.CONNECTION_PRIORITY_HIGH);
            BluetoothGattCharacteristic tx = g.getService(SERVICE).getCharacteristic(TX);
            g.setCharacteristicNotification(tx, true);
            BluetoothGattDescriptor cccd = tx.getDescriptor(CCCD);
            if (cccd == null) {
                ready(g);
            } else if (Build.VERSION.SDK_INT >= 33) {
                g.writeDescriptor(cccd, BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE);
            } else {
                cccd.setValue(BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE);
                g.writeDescriptor(cccd);
            }
        }

        @Override
        public void onDescriptorWrite(BluetoothGatt g, BluetoothGattDescriptor d, int status) {
            ready(g);
        }

        private void ready(BluetoothGatt g) {
            rx = g.getService(SERVICE).getCharacteristic(RX);
            Native.bleState(4, name(g.getDevice()));
        }

        @Override
        public void onCharacteristicWrite(BluetoothGatt g, BluetoothGattCharacteristic c, int status) {
            main.post(() -> {
                if (out == null) return;
                if (status != BluetoothGatt.GATT_SUCCESS) {
                    out = null;
                    Native.bleError("Bluetooth write failed (" + status + "). Send again.");
                    return;
                }
                Native.bleProgress(offset, out.length);
                writeNext();
            });
        }

        @Override
        public void onCharacteristicChanged(BluetoothGatt g, BluetoothGattCharacteristic c, byte[] value) {
            Native.bleReceived(value);
        }

        @Override
        @SuppressWarnings("deprecation")
        public void onCharacteristicChanged(BluetoothGatt g, BluetoothGattCharacteristic c) {
            // Android 12 and earlier.
            if (Build.VERSION.SDK_INT < 33) Native.bleReceived(c.getValue());
        }
    };
}
